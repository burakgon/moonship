//! Profiles: the agents as the user set them up on this computer. One is an
//! agent with a name, and what is its own: the program, a home folder (and
//! so a login), what is added to its command and to its environment, and
//! the model and effort it starts with. Each agent has one without a name,
//! which is the agent as it is installed; `claude@work` is a second one.
//!
//! They are kept in a text file beside the settings, which people and
//! agents read and write alike, on the computer that runs the agents: a
//! window or a phone elsewhere names a profile, and this computer starts it.
//!
//! The Core alone reads the file, where it opens a Terminal: it gives the
//! Terminal's environment all the profile says, and what starts the agent
//! there, the launcher or a chat, takes the program and the words from it.
//! So a Terminal goes on as it was started, whatever the file says later,
//! and nothing depends on where a program in it would look for the file.
//!
//! Since 0.29 a profile also says what goes on in its place: the profile
//! started where its plan is used up (`fallback`), whether pickers leave it
//! out (`hidden`), and the colour it is marked with wherever it is named.
//! None of these changes what a start runs.
//!
//! Nothing is ever started as another account than the one that was meant.
//! Where a line that says whose it is does not read, its profile is there and
//! starts nothing, and says which line; where the whole file does not, none
//! does. A profile that is not there any more is not its agent as installed.

use crate::agents::{Agent, OFFERED};
use crate::store::{New, Store, Trouble, bytes_of, lines_of, text_of};
use std::path::{Path, PathBuf};

pub mod access;
pub mod elsewhere;
#[cfg(test)]
mod kept;

/// What a profile may say, in the order the file is written in.
pub const KEYS: [&str; 10] = ["name", "program", "home", "arguments", "environment", "model", "effort", "fallback", "hidden", "colour"];

/// The colours a profile may be marked with, in the order a person is
/// offered them: the window draws each as the project colour of its place.
pub const COLOURS: [&str; 8] = ["blue", "orange", "purple", "teal", "red", "green", "pink", "yellow"];

/// Tells what runs in a Terminal started through a profile which one it
/// is, the program it runs and the words it adds, and which variables are
/// the profile's: a login shell's exports do not replace those, and no
/// other Terminal inherits them.
pub const VARIABLE: &str = "MOONSHIP_PROFILE";
pub const PROGRAM: &str = "MOONSHIP_PROFILE_PROGRAM";
pub const ARGUMENTS: &str = "MOONSHIP_PROFILE_ARGUMENTS";
pub const KEEP: &str = "MOONSHIP_PROFILE_KEEP";

#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub agent: Agent,
    /// What follows the `@` in its id: none for the agent as it is.
    pub slug: String,
    /// What the user calls it, shown beside the agent's own name.
    pub name: String,
    /// The program in place of the one found, as written.
    pub program: String,
    /// A home folder of its own, as written: its settings, its
    /// conversations and its login are there.
    pub home: String,
    /// What is added to its command, as written.
    pub arguments: String,
    /// What is added to its environment, as written: `NAME=value` words.
    pub environment: String,
    /// The names of variables a test build kept the values of apart from
    /// the file, as words: read, so that nothing starts without them
    /// (`unkept`), and never written for anyone.
    pub secret: String,
    /// What it starts with unless told otherwise.
    pub model: String,
    pub effort: String,
    /// The profile started in its place where its plan is used up, by id;
    /// none by default.
    pub fallback: String,
    /// `yes` where pickers leave it out: it is still set up, signed in and
    /// resumed.
    pub hidden: String,
    /// The colour it is marked with, one of `COLOURS`; none for no mark.
    pub colour: String,
    /// The first of its lines that says as whom its agent starts (`WHOSE`) and
    /// does not read. It starts nothing until that line does.
    pub unread: Option<Problem>,
}

/// What says as whom an agent starts, and with what.
const WHOSE: [&str; 5] = ["program", "home", "arguments", "environment", "secret"];

/// A line of the file not understood: its number, and why. The number is none
/// (0) where it is the whole file, which could not be read.
pub type Problem = (usize, String);

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Profiles {
    pub list: Vec<Profile>,
    pub problems: Vec<Problem>,
    /// Why the file could not be read, where that is so. Nobody knows what it
    /// says then: each agent is there by itself and starts nothing, and that is
    /// what any profile named is ([`Profiles::find`]).
    pub unread: Option<String>,
}

/// What a start through a profile runs. Its program and the words it adds
/// are put in where the agent itself is started, from what the Terminal is
/// told: the same on a first start, when it is resumed, and as a chat.
#[derive(Debug, PartialEq)]
pub struct Start {
    /// The profile's id, as the Terminal is to remember it.
    pub id: String,
    /// The arguments of this start alone, as one line: the Terminal is to
    /// remember them too, and its agent gets them again when it comes back.
    pub extras: String,
    /// The words to run in place of those given. A model and an effort the
    /// start says are among them and nowhere else: they are that start's,
    /// and the profile stays as the person set it up.
    pub argv: Vec<String>,
    /// What its environment adds, the last word.
    pub env: Vec<(String, String)>,
    /// The home of its own, which is to be there.
    pub home: Option<PathBuf>,
    /// The folder its agent keeps its own in, where that is not its usual
    /// one: Moonship is set up there as it is in that one.
    pub keeps: Option<PathBuf>,
}

/// The profile of the Terminal a new one stands in for, and the arguments
/// that Terminal's own start was given.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Through<'a> {
    pub profile: &'a str,
    pub extras: &'a str,
}

impl<'a> Through<'a> {
    /// Through a profile, with no arguments of a start.
    pub fn plain(profile: &'a str) -> Self {
        Through { profile, extras: "" }
    }
}

/// What a Terminal was told of its profile: which it is, the program in
/// place of the one found, and the words added to its command.
#[derive(Debug, Default, PartialEq)]
pub struct Told {
    pub profile: String,
    pub program: Option<PathBuf>,
    pub words: Vec<String>,
}

/// What this program's Terminal was told of its profile, where that is one
/// of `agent`'s.
pub fn told(agent: Agent) -> Told {
    let var = |name: &str| std::env::var(name).ok();
    let Some(profile) = var(VARIABLE).filter(|id| named(id).is_some_and(|(of, _)| of == agent)) else { return Told::default() };
    Told {
        profile,
        program: var(PROGRAM).filter(|program| program.starts_with('/')).map(PathBuf::from),
        words: var(ARGUMENTS).and_then(|line| crate::settings::words(&line)).unwrap_or_default(),
    }
}

/// The effort the profile of `agent` that this program's Terminal goes
/// through starts with, where that says one.
pub fn effort(agent: Agent) -> Option<String> {
    let (id, all) = (told(agent).profile, read());
    let profile = if id.is_empty() { all.alone(agent, "").ok().flatten() } else { all.of(&id) };
    profile.map(|profile| profile.effort.clone()).filter(|effort| !effort.is_empty())
}

/// The program of `agent` for what runs here: its profile's, or else the
/// one found. None as well where nothing is to be started here ([`needed`]).
pub fn program(agent: Agent) -> Option<PathBuf> {
    needed(agent).ok()
}

/// The same, or why there is none, in a person's words. Nothing of a profile
/// that is away is started in another account.
pub fn needed(agent: Agent) -> Result<PathBuf, String> {
    if let Some(away) = away(agent) {
        return Err(away.why);
    }
    let told = told(agent);
    // A chat that was opened to be read has the name alone ([`Profiles::gives`]),
    // and begins anew with all of it once that is there again.
    if !told.profile.is_empty() && std::env::var_os(KEEP).is_none() {
        let title = read().known(&told.profile).map_or(told.profile, |profile| profile.title());
        return Err(format!("{title} can start again now: close this conversation and open it again."));
    }
    told.program.or_else(|| agent.program()).ok_or_else(|| format!("{} is not installed on this computer.", agent.title()))
}

/// A profile that nothing goes through now, and why, in a person's words.
#[derive(Debug, Clone, PartialEq)]
pub struct Away {
    pub id: String,
    pub why: String,
}

/// The profile of `agent` that this program's Terminal goes through, where
/// nothing does now: asked anew each time, as it may be there again.
pub fn away(agent: Agent) -> Option<Away> {
    let id = told(agent).profile;
    let why = read().away(&id)?;
    Some(Away { id, why })
}

fn was_removed(id: &str) -> String {
    format!("Its profile {id} was removed.")
}

/// Whether a chat with `agent` starts with its profile's arguments: Codex's
/// chats share one server, and Antigravity's and OpenCode's take none before
/// their ACP mode (OpenCode's own are its screen's, and neither peer gives it
/// any in a chat).
pub fn chat_takes_arguments(agent: Agent) -> bool {
    !matches!(agent, Agent::Codex | Agent::Antigravity | Agent::OpenCode)
}

/// Of the words a profile adds, those a chat passes on. Claude Code and Pi
/// take every option with what follows it but those the chat sets itself,
/// and no word before the first option, which would be a message. An agent
/// over ACP takes them all, before what starts its ACP mode. Codex's chats
/// share one server, and Antigravity's and OpenCode's take none. What a chat
/// may do unasked is told it by the mode it begins in (`access`), never by one
/// of these: Claude Code takes its flag for everything over any mode.
pub fn chat_words(agent: Agent, words: &[String]) -> Vec<String> {
    const OWN: [&str; 29] = [
        "-p", "--print", "--input-format", "--output-format", "--json-schema", "--verbose", "--include-partial-messages",
        "--replay-user-messages", "--permission-prompt-tool", "--permission-mode", "--thinking-display", "--resume", "-r",
        "--continue", "-c", "--session-id", "--fork-session", "--no-session-persistence", "--model", "--effort", "--from-pr",
        "--teleport", "--remote", "--help", "-h", "--version", "-v", "--dangerously-skip-permissions",
        "--allow-dangerously-skip-permissions",
    ];
    // What a chat with Pi sets itself, and what would make it no chat.
    const PI: [&str; 22] = [
        "--mode", "--print", "-p", "--continue", "-c", "--resume", "-r", "--session", "--session-id", "--fork", "--no-session",
        "--model", "--provider", "--thinking", "--export", "--list-models", "--help", "-h", "--version", "-v", "--name", "-n",
    ];
    let own: &[&str] = match agent {
        Agent::Claude => &OWN,
        Agent::Pi => &PI,
        Agent::Codex | Agent::Antigravity | Agent::OpenCode => return Vec::new(),
        Agent::Acp(_) => return words.iter().take_while(|word| *word != "--").cloned().collect(),
    };
    let mut kept = Vec::new();
    let mut keep = false;
    for word in words.iter().take_while(|word| *word != "--") {
        if word.starts_with('-') {
            keep = !own.contains(&word.split_once('=').map_or(word.as_str(), |(flag, _)| flag));
        }
        if keep {
            kept.push(word.clone());
        }
    }
    kept
}

impl Profile {
    /// `agent` as it is installed, with nothing said of it.
    pub fn plainly(agent: Agent) -> Profile {
        Profile::new(agent, "")
    }

    fn new(agent: Agent, slug: &str) -> Profile {
        Profile {
            agent,
            slug: slug.into(),
            name: String::new(),
            program: String::new(),
            home: String::new(),
            arguments: String::new(),
            environment: String::new(),
            secret: String::new(),
            model: String::new(),
            effort: String::new(),
            fallback: String::new(),
            hidden: String::new(),
            colour: String::new(),
            unread: None,
        }
    }

    /// Whether pickers leave it out.
    pub fn is_hidden(&self) -> bool {
        self.hidden == "yes"
    }

    /// What `key` of it says, as written.
    pub fn said(&self, key: &str) -> &str {
        match key {
            "name" => &self.name,
            "program" => &self.program,
            "home" => &self.home,
            "arguments" => &self.arguments,
            "environment" => &self.environment,
            "model" => &self.model,
            "effort" => &self.effort,
            "fallback" => &self.fallback,
            "hidden" => &self.hidden,
            "colour" => &self.colour,
            _ => "",
        }
    }

    /// How it is named where an agent is: `claude`, `claude@work`.
    pub fn id(&self) -> String {
        if self.slug.is_empty() { self.agent.name().into() } else { format!("{}@{}", self.agent.name(), self.slug) }
    }

    /// How it reads to a person: the agent, and its own name where it has one.
    pub fn title(&self) -> String {
        match (self.name.as_str(), self.slug.as_str()) {
            ("", "") => self.agent.title().into(),
            ("", slug) => format!("{} · {slug}", self.agent.title()),
            (name, _) => format!("{} · {name}", self.agent.title()),
        }
    }

    /// Whether it starts the agent just as it is installed.
    pub fn plain(&self) -> bool {
        self.unread.is_none() && [&self.program, &self.home, &self.arguments, &self.environment, &self.secret, &self.model, &self.effort].iter().all(|said| said.is_empty())
    }

    /// The program it runs in place of the one found.
    pub fn runs(&self) -> Option<PathBuf> {
        folder(&self.program)
    }

    /// The home folder of its own.
    pub fn lives(&self) -> Option<PathBuf> {
        folder(&self.home)
    }

    /// The folder its agent keeps its own in when it is started through
    /// it, where the profile moves that: its home, or what the variables it
    /// names make of it, the last of a name as in the Terminal. None where
    /// that is the agent's usual folder, and for an agent in whose folder
    /// Moonship keeps nothing.
    pub fn keeps(&self) -> Option<PathBuf> {
        kept_by(self.agent, &self.variables())
    }

    /// The variables of its `secret` line, each once: a test build kept
    /// their values apart from the file, and this computer has none.
    pub fn unkept(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for name in crate::settings::words(&self.secret).unwrap_or_default() {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }

    /// Why nobody knows as whom its agent starts: a line that says so does not
    /// read, or the whole file.
    pub fn reads(&self) -> Result<(), String> {
        match &self.unread {
            None => Ok(()),
            Some((0, why)) => Err(why.clone()),
            Some((line, why)) => {
                let file = path().map(|path| crate::projects::tools::tilde(&path)).unwrap_or_default();
                Err(format!("{} starts nothing: line {line} of {file} does not read ({why}). Correct it there or on the Agents page.", self.title()))
            }
        }
    }

    /// Why its agent does not start: a line of it does not read, or without
    /// the values of `unkept` it would sign in as another.
    pub fn whole(&self) -> Result<(), String> {
        self.reads()?;
        let unkept = self.unkept();
        let (has, them) = match unkept.len() {
            0 => return Ok(()),
            1 => ("has", "it"),
            _ => ("have", "them"),
        };
        Err(format!("{} did not start: {} {has} no value on this computer, locked by a test build of Moonship. Give {them} again on the Agents page.", self.title(), crate::versions::and(&unkept)))
    }

    /// What it has its agent do unasked, as `access` names it, where its
    /// arguments say so.
    pub fn access(&self) -> Option<&'static str> {
        access::said(self.agent, &crate::settings::words(&self.arguments)?)
    }

    /// What it adds to the environment: its home, then what it names.
    pub fn variables(&self) -> Vec<(String, String)> {
        let home = home_variable(self.agent).zip(self.lives()).map(|(name, home)| (name.to_owned(), home.to_string_lossy().into_owned()));
        let named = crate::settings::words(&self.environment).unwrap_or_default().into_iter().filter_map(|word| word.split_once('=').map(|(name, value)| (name.to_owned(), value.to_owned())));
        home.into_iter().chain(named).collect()
    }

    /// All the Terminal started through it finds in its environment: what
    /// the profile adds, which profile it is, its program and its words,
    /// and which of the variables are the profile's.
    pub fn environment(&self) -> Vec<(String, String)> {
        self.environment_with("")
    }

    /// The same for a start that was given `extras` of its own: they follow
    /// the profile's arguments, and stand for them in what the agent may do.
    pub fn environment_with(&self, extras: &str) -> Vec<(String, String)> {
        let mut env = self.variables();
        let keep = env.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(",");
        env.push((VARIABLE.to_owned(), self.id()));
        env.extend(self.runs().map(|program| (PROGRAM.to_owned(), program.to_string_lossy().into_owned())));
        let says = |line: &str| access::said(self.agent, &crate::settings::words(line).unwrap_or_default()).is_some();
        let own = if says(extras) { access::written(self.agent, &self.arguments, "").ok() } else { None };
        let arguments = [own.as_deref().unwrap_or(&self.arguments), extras].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ");
        env.extend((!arguments.is_empty()).then_some((ARGUMENTS.to_owned(), arguments)));
        env.push((KEEP.to_owned(), keep));
        env
    }

    fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        check(self.agent, key, value)?;
        let field = match key {
            "name" => &mut self.name,
            "program" => &mut self.program,
            "home" => &mut self.home,
            "arguments" => &mut self.arguments,
            "environment" => &mut self.environment,
            "secret" => &mut self.secret,
            "model" => &mut self.model,
            "fallback" => &mut self.fallback,
            "hidden" => &mut self.hidden,
            "colour" => &mut self.colour,
            _ => &mut self.effort,
        };
        value.clone_into(field);
        Ok(())
    }
}

/// The folder `agent` keeps its own in where `variables` are added to its
/// environment, as `Profile::keeps` tells it of a profile's.
pub fn kept_by(agent: Agent, variables: &[(String, String)]) -> Option<PathBuf> {
    let last = |name: &str| variables.iter().rev().find(|(known, _)| known == name).map(|(_, value)| value.as_str());
    let whole = |name: &str| last(name).map(PathBuf::from).filter(|folder| folder.is_absolute());
    let (named, usual) = match agent {
        Agent::Claude => (whole("CLAUDE_CONFIG_DIR"), ".claude"),
        Agent::Codex => (whole("CODEX_HOME"), ".codex"),
        // Pi takes ~ in its variable as the home folder.
        Agent::Pi => (last("PI_CODING_AGENT_DIR").and_then(folder), ".pi/agent"),
        Agent::OpenCode | Agent::Antigravity | Agent::Acp(_) => return None,
    };
    named.or_else(|| Some(whole("HOME")?.join(usual)))
}

/// The same of the program `pid`, in which `agent` runs or which starts it: by
/// the variables it was started with itself. None where the system does not
/// tell those.
pub fn kept_by_program(agent: Agent, pid: crate::sys::Pid) -> Option<PathBuf> {
    let variables = crate::sys::variables(pid).into_iter().filter_map(|(name, value)| Some((name, value.into_string().ok()?)));
    kept_by(agent, &variables.collect::<Vec<_>>())
}

/// The variable that gives an agent a home of its own, for those whose
/// login is known to follow it.
pub fn home_variable(agent: Agent) -> Option<&'static str> {
    match agent {
        Agent::Claude => Some("CLAUDE_CONFIG_DIR"),
        Agent::Codex => Some("CODEX_HOME"),
        Agent::OpenCode | Agent::Pi | Agent::Antigravity | Agent::Acp(_) => None,
    }
}

/// `~`, a path from it, or a full path: given as it is, never followed
/// through a link, since Claude Code names its login after these very words.
fn folder(value: &str) -> Option<PathBuf> {
    let home = || std::env::var_os("HOME").map(PathBuf::from).filter(|home| home.is_absolute());
    match value {
        "~" => home(),
        _ if let Some(rest) = value.strip_prefix("~/") => Some(home()?.join(rest)),
        _ if value.starts_with('/') => Some(PathBuf::from(value)),
        _ => None,
    }
}

/// Whether what follows an `@` can name a profile.
pub fn valid_slug(slug: &str) -> bool {
    (1..=32).contains(&slug.len()) && slug.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit()) && slug.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"_-".contains(&c))
}

/// A slug for a profile called `name`, which none of `taken` has: its
/// letters and digits, lowered, with a number where that is needed.
pub fn slug_for(name: &str, taken: &[&str]) -> String {
    let mut slug = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        match c {
            'a'..='z' | '0'..='9' => slug.push(c),
            'ç' => slug.push('c'),
            'ğ' => slug.push('g'),
            'ı' => slug.push('i'),
            'ö' => slug.push('o'),
            'ş' => slug.push('s'),
            'ü' => slug.push('u'),
            // A mark over the letter before it, as İ leaves when lowered.
            '\u{300}'..='\u{36f}' => {}
            _ if !slug.is_empty() && !slug.ends_with('-') => slug.push('-'),
            _ => {}
        }
    }
    let slug = slug.trim_end_matches('-');
    let slug = if slug.is_empty() { "other" } else { &slug[..slug.len().min(24)] }.trim_end_matches('-').to_owned();
    (1..).map(|n| if n == 1 { slug.clone() } else { format!("{slug}-{n}") }).find(|slug| !taken.contains(&slug.as_str())).unwrap_or(slug)
}

/// Why `value` cannot be what `key` says of a profile of `agent`.
pub fn check(agent: Agent, key: &str, value: &str) -> Result<(), String> {
    // A byte that is no text was read as the last of these.
    if value.chars().any(|c| c.is_control() || c == '\u{fffd}') {
        return Err(format!("{key} is one line of plain text"));
    }
    match key {
        "name" if value.chars().count() > 40 => Err("name is at most 40 characters".into()),
        "program" | "home" if !value.is_empty() && folder(value).is_none() => Err(format!("{key} is a full path, or one from ~, not {value:?}")),
        "home" if !value.is_empty() && home_variable(agent).is_none() => Err(format!("a home of its own is for Claude Code and Codex: give {} its variables with environment", agent.title())),
        "arguments" => match crate::settings::words(value) {
            None => Err("arguments has a quote or a backslash left open".into()),
            // Added on every start, also when a conversation is resumed.
            Some(words) if words.first().is_some_and(|first| !first.starts_with('-')) => Err(format!("arguments are options, as --chrome: {:?} would be said to the agent on every start", words[0])),
            Some(words) => match words.iter().find(|word| picks(agent).contains(&word.split_once('=').map_or(word.as_str(), |(flag, _)| flag))) {
                Some(word) => Err(format!("{word} picks the conversation, which Moonship does: leave it out")),
                None => Ok(()),
            },
        },
        "environment" => match crate::settings::words(value) {
            None => Err("environment has a quote or a backslash left open".into()),
            // Never the value, which may be a key.
            Some(words) => words.iter().try_for_each(|word| match word.split_once('=') {
                Some((name, _)) => variable_name(name),
                None => Err("environment is words as NAME=value".into()),
            }),
        },
        "secret" => match crate::settings::words(value) {
            None => Err("secret has a quote or a backslash left open".into()),
            Some(words) => words.iter().try_for_each(|name| variable_name(name)),
        },
        "model" | "effort" if value.contains(char::is_whitespace) => Err(format!("{key} is one word")),
        "fallback" if !value.is_empty() && named(value).is_none() => Err(format!("fallback is a profile, as claude@personal, not {value:?}")),
        "hidden" if !["", "yes", "no"].contains(&value) => Err(format!("hidden is yes or no, not {value:?}")),
        "colour" if !value.is_empty() && !COLOURS.contains(&value) => Err(format!("colour is one of {}, not {value:?}", COLOURS.join(", "))),
        _ if KEYS.contains(&key) => Ok(()),
        _ => Err(no_key(key)),
    }
}

/// What is said of a profile that is not there.
fn gone(id: &str) -> String {
    format!("There is no profile called {id} on this computer.")
}

/// The id in a heading. None as well where that is not closed: it begins a
/// profile all the same, so that what follows it is not the one's before it.
fn heading(line: &str) -> Option<&str> {
    line.trim().strip_prefix('[')?.strip_suffix(']').map(str::trim)
}

fn begins(line: &str) -> bool {
    line.trim_start().starts_with('[')
}

/// What a request reads that names `key`, which no profile has.
fn no_key(key: &str) -> String {
    format!("a profile has {}, not {key:?}", KEYS.join(", "))
}

/// Why `name` cannot be the name of a variable of a profile.
pub fn variable_name(name: &str) -> Result<(), String> {
    match name {
        _ if name.starts_with("MOONSHIP_") => Err(format!("{name} is Moonship's own")),
        _ if crate::core::foreign(name) || ["TERM", "COLORTERM", "TERM_PROGRAM", "TERM_PROGRAM_VERSION"].contains(&name) => Err(format!("{name} is the Terminal's own")),
        _ if !name.is_empty() && !name.starts_with(|c: char| c.is_ascii_digit()) && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') => Ok(()),
        _ => Err(format!("{name:?} is not a name: a name is letters, digits and _, and does not begin with a digit")),
    }
}

/// Whether the value of a variable called `name` may be a key, and is told
/// only when it is asked for alone: one of the parts of its name between
/// `_` has in it, in any case, a word keys are named with, or is `AUTH` or
/// `PAT`. More is hidden than is a key (`KEYBOARD_LAYOUT`): a value shown by
/// mistake on a screen others see costs more than a press on its eye.
pub fn looks_secret(name: &str) -> bool {
    const IN: [&str; 6] = ["KEY", "TOKEN", "SECRET", "PASSW", "PWD", "CREDENTIAL"];
    const IS: [&str; 2] = ["AUTH", "PAT"];
    name.split('_').any(|part| {
        let part = part.to_ascii_uppercase();
        IN.iter().any(|word| part.contains(word)) || IS.contains(&part.as_str())
    })
}

/// The beginnings of the keys services issue, by which a value is a key
/// whatever its variable is called.
const ISSUED: [&str; 11] = ["sk-", "ghp_", "gho_", "ghs_", "github_pat_", "glpat-", "xoxb-", "xoxp-", "AKIA", "AIza", "hf_"];

/// Whether a key stands within `value`: after a name of one, as in a row of
/// headers (`{"Authorization":"Bearer …"}`) or in what an address asks for,
/// or as a word that begins as those that services issue do.
fn holds_a_key(value: &str) -> bool {
    let is_of_a_name = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
    let quotes = |c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '\\');
    value.split(|c| !is_of_a_name(c)).any(|word| word.len() >= 16 && ISSUED.iter().any(|start| word.starts_with(start)))
        || value.match_indices([':', '=']).any(|(at, _)| {
            let name = value[..at].trim_end_matches(quotes).rsplit(|c| !is_of_a_name(c)).next().unwrap_or_default().replace('-', "_").to_ascii_lowercase();
            let says = value[at + 1..].trim_start_matches(quotes).starts_with(|c| !matches!(c, ',' | ';' | '&' | '}'));
            says && (looks_secret(&name) || ["authorization", "proxy_authorization", "cookie"].contains(&name.as_str()))
        })
}

/// Whether the variable `name` holding `value` is hidden until it is asked
/// for alone: its name looks like a key's, or its value begins as keys that
/// services issue do, is an address with a password in it, or has a key
/// within it.
pub fn hidden(name: &str, value: &str) -> bool {
    looks_secret(name) || ISSUED.iter().any(|start| value.starts_with(start)) || has_password(value) || holds_a_key(value)
}

/// Whether `value` is an address with a password before its host, as a
/// database's is: `postgresql://reader:word@host/data`.
fn has_password(value: &str) -> bool {
    password_of(value).is_some()
}

/// The password before the host of an address that has one there: `word` of
/// `postgresql://reader:word@host/data`.
pub(crate) fn password_of(address: &str) -> Option<&str> {
    let (_, rest) = address.split_once("://")?;
    let place = rest.split(['/', '?', '#']).next()?;
    // A password may hold one of these, and then the @ comes after it.
    let (who, _) = place.rsplit_once('@').or_else(|| rest.rsplit_once('@'))?;
    let (_, password) = who.split_once(':').filter(|(name, _)| !name.contains(['/', '?', '#', '[']))?;
    let start = password.split(['/', '?', '#']).next()?;
    // Where the @ belongs to a path, a port stands there.
    (!start.is_empty() && (start == password || !start.bytes().all(|c| c.is_ascii_digit()))).then_some(password)
}

/// The options by which each agent is told which conversation to go on
/// with, or to say one thing and end: Moonship gives these itself.
fn picks(agent: Agent) -> &'static [&'static str] {
    match agent {
        Agent::Claude => &["--resume", "-r", "--continue", "-c", "--session-id", "--fork-session", "--print", "-p"],
        Agent::Codex => &[],
        Agent::Antigravity => &["--conversation"],
        Agent::Pi => &["--session", "--resume", "-r", "--continue", "-c", "--print", "-p"],
        Agent::OpenCode => &["--session", "-s", "--continue", "-c"],
        Agent::Acp(at) => crate::agents::acp::spoken(at).map_or(&[], |spoken| spoken.picks),
    }
}

/// The agent and the slug an id names: `claude`, `agy@fast`.
pub fn named(id: &str) -> Option<(Agent, &str)> {
    let (agent, slug) = id.split_once('@').unwrap_or((id, ""));
    let agent = OFFERED.into_iter().find(|a| a.name() == agent)?;
    (slug.is_empty() && !id.contains('@') || valid_slug(slug)).then_some((agent, slug))
}

impl Profiles {
    /// Those of a file that could not be read, and why.
    fn none_reads(why: String) -> Profiles {
        let list = OFFERED.map(|agent| Profile { unread: Some((0, why.clone())), ..Profile::new(agent, "") }).into();
        Profiles { list, problems: Vec::new(), unread: Some(why) }
    }

    /// The profiles a file's text gives. A line that is not understood is a
    /// problem, told with its number, and the rest still counts.
    pub fn parse(text: &str) -> Profiles {
        let mut profiles = Profiles::default();
        // The profile the lines belong to; none under a heading not understood.
        let mut at: Option<usize> = None;
        let mut began = false;
        for (number, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let problem = if begins(line) {
                began = true;
                at = None;
                let id = heading(line).unwrap_or(line);
                match named(id) {
                    None if heading(line).is_none() => format!("a heading ends with a bracket, as [claude@work]: {line:?}"),
                    None => format!("not a profile: {id:?}; one is an agent ({}), alone or with @ and a name of small letters and digits", OFFERED.map(Agent::name).join(", ")),
                    Some((agent, slug)) if profiles.find(agent, slug).is_some() => format!("{id} is there twice"),
                    Some((agent, slug)) => {
                        profiles.list.push(Profile::new(agent, slug));
                        at = Some(profiles.list.len() - 1);
                        continue;
                    }
                }
            } else if !began {
                "a profile begins with its heading, as [claude] or [claude@work]".to_owned()
            } else {
                // Under a heading that was not understood: told once, there.
                let Some(profile) = at.and_then(|at| profiles.list.get_mut(at)) else { continue };
                // A key that a later Moonship writes is no reason to start
                // nothing; what says nothing at all may be of any.
                let (whose, read) = match line.split_once('=') {
                    Some((key, value)) => (WHOSE.contains(&key.trim()), profile.set(key.trim(), value.trim())),
                    None => (true, Err(format!("not a line of a profile: {line:?}; one is a name, =, and a value"))),
                };
                let Err(problem) = read else { continue };
                if whose {
                    profile.unread.get_or_insert_with(|| (number + 1, problem.clone()));
                }
                problem
            };
            profiles.problems.push((number + 1, problem));
        }
        profiles
    }

    fn find(&self, agent: Agent, slug: &str) -> Option<&Profile> {
        self.list.iter().find(|profile| profile.agent == agent && (profile.slug == slug || self.unread.is_some()))
    }

    /// That every folder a profile has `agent` keep its own in is known, or
    /// why not. Nothing is taken out of a folder before that because no
    /// profile seems to have it.
    pub fn sure(&self, agent: Agent) -> Result<(), String> {
        self.list.iter().filter(|profile| profile.agent == agent).try_for_each(Profile::reads)
    }

    /// The profile an id names.
    pub fn of(&self, id: &str) -> Option<&Profile> {
        let (agent, slug) = named(id)?;
        self.find(agent, slug)
    }

    /// The same, or the agent's own where the file says nothing of it.
    pub fn known(&self, id: &str) -> Option<Profile> {
        let (agent, slug) = named(id)?;
        self.find(agent, slug).cloned().or_else(|| slug.is_empty().then(|| Profile::new(agent, "")))
    }

    /// Whose sign-in each of `offered` uses: the first of them whose agent
    /// keeps its own in the same folder, the agent's usual one included.
    /// Of one that does not read, that is nobody's.
    fn signs_in<'a>(offered: &'a [Profile], profile: &'a Profile) -> &'a Profile {
        let same = |first: &&Profile| first.agent == profile.agent && first.keeps() == profile.keeps() && [*first, profile].iter().all(|one| one.unread.is_none());
        offered.iter().find(same).unwrap_or(profile)
    }

    /// Which of `offered` a profile is one reading of its plan with: the
    /// first that the reading's file is named the same for, by who is
    /// signed in aside, which follows from the rest.
    fn reads_as<'a>(offered: &'a [Profile], profile: &'a Profile) -> &'a Profile {
        let kept = |profile: &Profile| crate::usage::kept_as(profile.agent, &profile.variables(), "");
        offered.iter().find(|first| first.agent == profile.agent && kept(first) == kept(profile) && [*first, profile].iter().all(|one| one.unread.is_none())).unwrap_or(profile)
    }

    /// Every profile of the agents in `installed`, in the agents' order and
    /// each agent's as written: the one without a name first, also where
    /// the file says nothing of it.
    pub fn offered(&self, installed: &[Agent]) -> Vec<Profile> {
        OFFERED.into_iter().filter(|agent| installed.contains(agent)).flat_map(|agent| {
            let plain = self.find(agent, "").cloned().unwrap_or_else(|| Profile::new(agent, ""));
            std::iter::once(plain).chain(self.list.iter().filter(move |profile| profile.agent == agent && !profile.slug.is_empty()).cloned())
        }).collect()
    }

    /// The folders the profiles have their agents keep their own in, each
    /// once, with the first profile that keeps its agent there.
    pub fn homes(&self) -> Vec<(String, Agent, PathBuf)> {
        let mut homes: Vec<(String, Agent, PathBuf)> = Vec::new();
        for profile in &self.list {
            if let Some(folder) = profile.keeps()
                && !homes.iter().any(|(_, agent, known)| *agent == profile.agent && *known == folder)
            {
                homes.push((profile.id(), profile.agent, folder));
            }
        }
        homes
    }

    /// Why nothing goes through the profile `id` now, in a person's words: it was
    /// removed, or what says as whom its agent starts does not read.
    pub fn away(&self, id: &str) -> Option<String> {
        if id.is_empty() {
            return None;
        }
        self.known(id).map_or_else(|| Some(was_removed(id)), |profile| profile.whole().err())
    }

    /// What a chat gets that is opened again through the profile `id`: all that
    /// this says, or its name alone where it starts nothing ([`needed`]).
    pub fn gives(&self, id: &str) -> Vec<(String, String)> {
        match self.of(id) {
            Some(profile) if profile.whole().is_ok() => profile.environment(),
            None if !id.contains('@') => Vec::new(),
            _ => vec![(VARIABLE.to_owned(), id.to_owned())],
        }
    }

    /// The profile a Terminal that was started through one goes on through:
    /// the one the file has; or the agent's own, of which the file need say
    /// nothing, where that start was given arguments, which are all it adds.
    pub fn kept(&self, through: Through) -> Option<Profile> {
        self.of(through.profile).cloned().or_else(|| {
            let (agent, slug) = named(through.profile)?;
            (slug.is_empty() && !through.extras.is_empty()).then(|| Profile::new(agent, ""))
        })
    }

    /// What runs the agent of profile `id` on this computer, a line each:
    /// the agent, its program (empty where it is not installed), the model
    /// the profile starts with, then each variable its environment adds.
    pub fn runs(&self, id: &str) -> Result<String, String> {
        let profile = self.known(id).ok_or_else(|| gone(id))?;
        profile.reads()?;
        let program = profile.runs().or_else(|| profile.agent.program()).map(|program| program.to_string_lossy().into_owned()).unwrap_or_default();
        let variables = profile.variables().into_iter().map(|(name, value)| format!("{name}={value}"));
        Ok([profile.agent.name().to_owned(), program, profile.model.clone()].into_iter().chain(variables).map(|line| line + "\n").collect())
    }

    /// The profile `agent` goes through where it is named alone: that of
    /// the Terminal that opens it where it is one of the same agent's, else
    /// its own where the file changes how it starts. An error where that
    /// Terminal's is not there any more: the agent's own is another account.
    pub fn alone(&self, agent: Agent, opener: &str) -> Result<Option<&Profile>, String> {
        let opens = self.of(opener).filter(|profile| profile.agent == agent);
        if opens.is_none() && named(opener).is_some_and(|(of, slug)| of == agent && !slug.is_empty()) {
            return Err(gone(opener));
        }
        let own = || self.find(agent, "").filter(|profile| !profile.plain());
        Ok(opens.filter(|profile| !(profile.slug.is_empty() && profile.plain())).or_else(own))
    }

    /// The profile a start of `argv` goes through, and what it runs then.
    ///
    /// What stands in for a Terminal, as its conversation resumed or the
    /// same as a chat, goes on through that Terminal's profile, `through`,
    /// whatever its words are. Else the first word says it: `claude@work`
    /// or `chat:claude@work` names one, and an agent named alone, by its
    /// word or by the path of its program, goes through the profile of the
    /// Terminal that opens it where that is one of the same agent's, so
    /// that a Helper works in its opener's home, and else through its own
    /// where the file changes how it starts. None for anything else: a
    /// shell, another program, an agent as it is installed.
    pub fn start(&self, argv: &[String], through: Option<Through>, opener: &str) -> Result<Option<Start>, String> {
        let started = |profile: &Profile, argv: Vec<String>, extras: &str| -> Result<Start, String> {
            profile.whole()?;
            Ok(Start { id: profile.id(), extras: extras.to_owned(), argv, env: profile.environment_with(extras), home: profile.lives(), keeps: profile.keeps() })
        };
        if let Some(through) = through {
            let start = match self.kept(through) {
                None if through.profile.contains('@') => Err(was_removed(through.profile)),
                profile => profile.map(|profile| started(&profile, argv.to_vec(), through.extras)).transpose(),
            };
            // Never in another account. A chat that is there is opened all the
            // same, to be read.
            let opens = argv.windows(2).any(|words| words[0] == "chat" && matches!(words[1].as_str(), "--open" | "--begin"));
            let alone = || Start { id: through.profile.to_owned(), extras: through.extras.to_owned(), argv: argv.to_vec(), env: self.gives(through.profile), home: None, keeps: None };
            return start.or_else(|why| if opens { Ok(Some(alone())) } else { Err(why) });
        }
        let Some(first) = argv.first() else { return Ok(None) };
        // `agent:` says that the words after it are Moonship's, as a chat's are.
        let (form, word) = match first.split_once(':') {
            Some(("chat", word)) => (Form::Chat, word),
            Some(("agent", word)) => (Form::Agent, word),
            _ => (Form::Plain, first.as_str()),
        };
        let chat = form == Form::Chat;
        let path = form == Form::Plain && word.starts_with('/');
        let (name, slug) = if path { (word.rsplit('/').next().unwrap_or_default(), None) } else { word.split_once('@').map_or((word, None), |(name, slug)| (name, Some(slug))) };
        let Some(agent) = OFFERED.into_iter().find(|agent| agent.name() == name || chat && agent.chat_name() == name) else {
            return if form == Form::Agent { Err(format!("{word} is no agent: one is {}.", OFFERED.map(Agent::name).join(", "))) } else { Ok(None) };
        };
        let found = match slug {
            Some(slug) => Some(self.find(agent, slug).filter(|_| !slug.is_empty()).ok_or_else(|| gone(word))?),
            None => self.alone(agent, opener)?,
        };
        let rest = &argv[1..];
        if form == Form::Plain {
            let Some(profile) = found else { return Ok(None) };
            // The agent by its own word, which the launcher finds, or by the
            // path it was checked at: every word after it is the agent's.
            let first = if path { first.clone() } else { agent.name().to_owned() };
            return started(profile, std::iter::once(first).chain(profile.chosen(false, rest)).chain(rest.iter().cloned()).collect(), "").map(Some);
        }
        let said = Said::read(chat, word, rest)?;
        let own = Profile::new(agent, "");
        let profile = match found {
            Some(profile) => profile,
            // A chat that says none of this starts as it always did.
            None if chat && said.model.is_none() && said.effort.is_none() && said.extras.is_empty() && said.arguments.is_none() => return Ok(None),
            // Said in Moonship's words, an agent starts as its own profile
            // also where the file says nothing of it.
            None => &own,
        };
        // This start's arguments: one line as typed, or the words after --.
        let extras = match said.arguments {
            Some(_) if !said.extras.is_empty() => return Err("Give this start's arguments once: with --arguments or after --.".into()),
            Some(line) => line.trim().to_owned(),
            None => join(said.extras),
        };
        if !extras.is_empty() {
            check(agent, "arguments", &extras)?;
            if chat && !chat_takes_arguments(agent) {
                return Err(format!("A chat with {} takes no arguments: open it in a Terminal to use them.", agent.title()));
            }
        }
        let mut told = profile.clone();
        if let Some(model) = said.model {
            // A model is chosen with its effort, also none.
            told.effort = said.effort.cloned().unwrap_or_default();
            told.model = spoken(agent, model, &told.effort);
        } else if let Some(effort) = said.effort {
            told.effort.clone_from(effort);
        }
        if chat && said.effort.is_some() && told.model.is_empty() {
            return Err("A chat is told an effort only with a model: choose a model too.".into());
        }
        // What it says of them is held to what a profile may say of them:
        // the agent is told it in the same words.
        for (key, new, old) in [("model", &told.model, &profile.model), ("effort", &told.effort, &profile.effort)] {
            if new != old {
                check(agent, key, new)?;
            }
        }
        let flags = if said.model.is_some() || said.effort.is_some() { told.flags(chat) } else { told.chosen(chat, said.others) };
        let first = if chat { format!("chat:{}", agent.chat_name()) } else { agent.name().to_owned() };
        let task = said.first.map(|text| crate::review::workspaces::first_words(agent.name(), text)).unwrap_or_default();
        started(profile, std::iter::once(first).chain(flags).chain(said.others.iter().cloned()).chain(task).collect(), &extras).map(Some)
    }
}

/// What a start in Moonship's words says after its agent.
struct Said<'a> {
    model: Option<&'a String>,
    effort: Option<&'a String>,
    /// A chat's other words, as they are.
    others: &'a [String],
    /// After `--`, the arguments of this start alone.
    extras: &'a [String],
    /// The same as one line, as it was typed: split where the agent is
    /// started, on its own computer.
    arguments: Option<&'a String>,
    /// The agent's own program's first words: a task, as a new workspace
    /// gives it. A chat keeps its `--first` among its words.
    first: Option<&'a String>,
}

impl<'a> Said<'a> {
    fn read(chat: bool, id: &str, rest: &'a [String]) -> Result<Self, String> {
        let mut said = Said { model: None, effort: None, others: &rest[..0], extras: &rest[..0], arguments: None, first: None };
        let mut at = 0;
        if chat {
            // As a chat reads its words: each at most once and in this
            // order, so that first words of `--` are words.
            fn value<'a>(rest: &'a [String], at: &mut usize, name: &str) -> Option<&'a String> {
                match &rest[*at..] {
                    [flag, value, ..] if flag == name => {
                        *at += 2;
                        Some(value)
                    }
                    _ => None,
                }
            }
            said.model = value(rest, &mut at, "--model");
            said.effort = value(rest, &mut at, "--effort");
            said.arguments = value(rest, &mut at, "--arguments");
            let begin = at;
            let _ = (value(rest, &mut at, "--resume"), value(rest, &mut at, "--first"));
            (said.others, said.extras) = match &rest[at..] {
                [] => (&rest[begin..], &rest[..0]),
                [dashes, extras @ ..] if dashes == "--" => (&rest[begin..at], extras),
                // What a chat does not take, the chat says itself.
                _ => (&rest[begin..], &rest[..0]),
            };
            return Ok(said);
        }
        loop {
            match &rest[at..] {
                [] => return Ok(said),
                [dashes, extras @ ..] if dashes == "--" => {
                    said.extras = extras;
                    return Ok(said);
                }
                [flag, value, ..] if ["--model", "--effort", "--arguments", "--first"].contains(&flag.as_str()) => {
                    *(match flag.as_str() {
                        "--model" => &mut said.model,
                        "--effort" => &mut said.effort,
                        "--arguments" => &mut said.arguments,
                        _ => &mut said.first,
                    }) = Some(value);
                    at += 2;
                }
                [flag] if ["--model", "--effort", "--arguments", "--first"].contains(&flag.as_str()) => return Err(format!("{flag} is followed by what it chooses")),
                [other, ..] => return Err(format!("agent:{id} takes --model, --effort, --arguments, --first and, after --, the agent's own arguments, not {other:?}")),
            }
        }
    }
}

/// How a start names its agent: by the agent's own word or path, with
/// every word after it the agent's; as a chat; or as the agent's own
/// program with the words after it Moonship's.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    Plain,
    Chat,
    Agent,
}

/// A model as a profile keeps it. Antigravity names each level of a model
/// as a model of its own, `pro-high`: kept is the model, `pro`, with the
/// level as its effort, also where the whole name was said.
fn spoken(agent: Agent, model: &str, effort: &str) -> String {
    let whole = || model.strip_suffix(effort).and_then(|model| model.strip_suffix('-')).filter(|model| !model.is_empty());
    if agent == Agent::Antigravity && !effort.is_empty() { whole().unwrap_or(model).to_owned() } else { model.to_owned() }
}

/// Words as one line that `settings::words` splits into the same words.
pub fn join(words: &[String]) -> String {
    let plain = |word: &str| !word.is_empty() && !word.starts_with('~') && word.chars().all(|c| c.is_alphanumeric() || "_@%+=:,./-".contains(c));
    let quoted = |word: &String| match word {
        word if plain(word) => word.clone(),
        word if !word.contains('\'') => format!("'{word}'"),
        word => format!("\"{}\"", word.replace('\\', "\\\\").replace('"', "\\\"").replace('$', "\\$").replace('`', "\\`")),
    };
    words.iter().map(quoted).collect::<Vec<_>>().join(" ")
}

impl Profile {
    /// The words that tell the agent the model and effort the profile
    /// starts with, where the start, whose other words are `rest`, names
    /// none: as a chat takes them, or the agent's own program.
    fn chosen(&self, chat: bool, rest: &[String]) -> Vec<String> {
        let says = |flags: &[&str]| rest.iter().any(|word| flags.iter().any(|flag| word == flag || word.strip_prefix(flag).is_some_and(|more| more.starts_with('='))));
        // A conversation taken up again has its own: a chat's by the chat's
        // word, the agent's own program's by the words that pick one, which
        // are each agent's own. Codex takes one up by a first word. A copy
        // of a chat goes on as that chat; one another agent continues has
        // nothing of it.
        let continued = || rest.windows(2).any(|pair| pair[0] == "--as" && pair[1] == "continue");
        let taken_up = if chat { says(&["--resume"]) || says(&["--from"]) && !continued() } else { says(picks(self.agent)) || self.agent == Agent::Codex && rest.first().is_some_and(|word| word == "resume" || word == "fork") };
        if taken_up || says(&["--model", "-m"]) { Vec::new() } else { self.flags(chat) }
    }

    /// The words that tell the agent the profile's model and effort.
    fn flags(&self, chat: bool) -> Vec<String> {
        // Antigravity names each level of a model as a model of its own.
        let kept = spoken(self.agent, &self.model, &self.effort);
        let level = if self.agent == Agent::Antigravity && !kept.is_empty() && !self.effort.is_empty() { format!("{kept}-{}", self.effort) } else { kept };
        match (level.as_str(), self.effort.as_str(), chat) {
            // A chat is told an effort only with a model.
            ("", "", _) | ("", _, true) => Vec::new(),
            (model, "", true) => vec!["--model".into(), model.into()],
            (model, effort, true) => vec!["--model".into(), model.into(), "--effort".into(), effort.into()],
            // The agent's own word for an effort alone: what follows the model's.
            ("", effort, false) => crate::models::flags(self.agent.name(), "", effort).split_off(2),
            (model, effort, false) => crate::models::flags(self.agent.name(), model, effort),
        }
    }
}


/// Where the heading of the profile `id` stands in `lines`, and the one of the
/// next, or the end.
fn section(lines: &[&str], id: &str) -> Option<(usize, usize)> {
    let at = lines.iter().position(|line| heading(line) == Some(id))?;
    let next = lines[at + 1..].iter().position(|line| begins(line));
    Some((at, next.map_or(lines.len(), |next| at + 1 + next)))
}

/// Whether `line` says `key`.
fn says(line: &str, key: &str) -> bool {
    !line.trim_start().starts_with('#') && line.split_once('=').is_some_and(|(name, _)| name.trim() == key)
}

/// What the profile `id` of `text` says of `key`, for who changes a part of
/// that. An error where the line does not read: the rest of it would be lost.
fn said(text: &str, id: &str, key: &str) -> Result<String, String> {
    let (agent, _) = named(id).ok_or_else(|| format!("not a profile: {id:?}"))?;
    let lines = lines_of(text);
    let line = section(&lines, id).and_then(|(at, end)| lines[at + 1..end].iter().rfind(|line| says(line, key)));
    let value = line.and_then(|line| line.split_once('=')).map_or("", |(_, value)| value.trim());
    check(agent, key, value).map(|()| value.to_owned())
}

/// `text` with `key` of the profile `id` saying `value`; an empty value
/// takes the line away. Where a person wrote several, the last is the one that
/// counts: that is changed, and the others go. Every other line stays as it is.
pub fn with(text: &str, id: &str, key: &str, value: &str) -> Result<String, String> {
    let (agent, _) = named(id).ok_or_else(|| format!("not a profile: {id:?}"))?;
    check(agent, key, value)?;
    let (title, line) = (format!("[{id}]"), format!("{key} = {value}"));
    let mut lines = lines_of(text);
    match section(&lines, id) {
        None if value.is_empty() => {}
        None => {
            if lines.last().is_some_and(|last| !last.trim().is_empty()) {
                lines.push("");
            }
            lines.extend([title.as_str(), line.as_str()]);
        }
        Some((at, end)) => {
            let mut all: Vec<usize> = (at + 1..end).filter(|n| says(lines[*n], key)).collect();
            match all.last().copied() {
                _ if value.is_empty() => {}
                Some(last) => {
                    lines[last] = &line;
                    all.pop();
                }
                // After the profile's last line that says something.
                None => {
                    let last = lines[at..end].iter().rposition(|line| !line.trim().is_empty()).map_or(at, |last| at + last);
                    lines.insert(last + 1, &line);
                }
            }
            for other in all.into_iter().rev() {
                lines.remove(other);
            }
        }
    }
    Ok(lines.join("\n") + "\n")
}

/// `text` without the profile `id` and its lines.
pub fn without(text: &str, id: &str) -> String {
    let mut kept = Vec::new();
    let mut inside = false;
    for line in lines_of(text) {
        if begins(line) {
            inside = heading(line) == Some(id);
        }
        if !inside {
            kept.push(line);
        }
    }
    while kept.last().is_some_and(|line| line.trim().is_empty()) {
        kept.pop();
    }
    if kept.is_empty() { String::new() } else { kept.join("\n") + "\n" }
}

/// What the file begins with when Moonship makes it.
pub const HEADER: &str = "# The agents as you set them up on this computer. A profile begins with its\n# heading, [claude] for the agent as it is installed or [claude@work] for\n# another; under it name = value lines: name, program, home, arguments,\n# environment, model, effort, fallback, hidden, colour. `moonship profiles`\n# tells what is wrong.\n";

/// Where the profiles are: beside the settings.
pub fn path() -> Option<PathBuf> {
    Some(crate::settings::path()?.with_file_name("profiles"))
}

/// What tells one state of the file from another, for who watches it: also
/// where it only became one that can be read.
pub fn stamp() -> Option<(std::time::SystemTime, u64)> {
    use std::os::unix::fs::MetadataExt as _;
    let file = std::fs::metadata(path()?).ok()?;
    let changed = std::time::Duration::new(file.ctime().try_into().ok()?, file.ctime_nsec().try_into().ok()?);
    Some((std::time::UNIX_EPOCH + changed, file.len()))
}


/// What a person reads while the file cannot be read.
fn unread(trouble: &Trouble) -> String {
    let trouble = trouble.to_string();
    format!("{} It says which accounts are yours, and no agent starts without it.", trouble.trim_end_matches(" Nothing was changed."))
}

/// The file's text: empty only where there is none.
fn text() -> Result<String, String> {
    let held = path().map(|path| Store::new(path).read()).transpose().map_err(|trouble| unread(&trouble))?;
    Ok(text_of(held.flatten().as_deref()))
}

/// The profiles of this computer.
pub fn read() -> Profiles {
    text().map_or_else(Profiles::none_reads, |text| Profiles::parse(&text))
}

/// The same for whoever takes something away that none of them has: an error
/// where the file or a line that says so does not read.
pub fn certain() -> Result<Profiles, String> {
    let profiles = read();
    OFFERED.into_iter().try_for_each(|agent| profiles.sure(agent)).map(|()| profiles)
}

/// Changes the file to what `make` makes of its text, with what else came of
/// that; nobody else changes it meanwhile. It is for its owner alone, as a value
/// may be a key. One that Moonship makes begins with a word on what it is, and
/// one that would say nothing goes, unless it is kept elsewhere.
fn change<T>(make: impl Fn(&str) -> Result<(String, T), String>) -> Result<T, String> {
    let store = Store::new(path().ok_or("There is no home folder to keep the profiles in.")?);
    let before = std::cell::Cell::new(0);
    let problems = |text: &str| Profiles::parse(text).problems.len();
    let (old, new, came) = store.change(
        |new| problems(&text_of(Some(new))) <= before.get(),
        |held| {
            let old = text_of(held);
            before.set(problems(&old));
            let (mut new, came) = make(&old)?;
            let empty = new.trim().is_empty();
            if old.is_empty() && !empty {
                new = format!("{HEADER}\n{new}");
            }
            let bytes = match held {
                None if empty => New::Same,
                Some(_) if empty && !store.path().is_symlink() => New::Gone,
                _ => New::Bytes(bytes_of(&new, held)),
            };
            Ok((bytes, (old, new, came)))
        },
    )?;
    left(&old, &new);
    Ok(came)
}

/// Makes the file at `path` where there is none, for whoever opens it to write
/// in it.
pub fn begin(path: &Path) -> Result<(), String> {
    Store::new(path).change(|_| true, |held| Ok((if held.is_none() { New::Bytes(HEADER.into()) } else { New::Same }, ())))
}

/// `text` with what `key` of the profile `id` says changed to `value`, as
/// `set` changes it: a program is one that runs on this computer, and
/// `variable` changes one of its environment, `NAME=value` adding or
/// replacing it and `NAME` alone taking it away, the others as they were.
pub fn changed(text: &str, id: &str, key: &str, value: &str) -> Result<String, String> {
    match key {
        "program" => runnable(value)?,
        "fallback" if value == id => return Err("fallback is another profile: a plan used up is not taken up again by itself".into()),
        "fallback" if !value.is_empty() && named(value).is_some() && Profiles::parse(text).known(value).is_none() => return Err(gone(value)),
        // Shown is said by no line at all.
        "hidden" if value == "no" => return with(text, id, key, ""),
        // Read where a test build wrote it, and no word to say one by.
        "secret" => return Err(no_key(key)),
        "variable" => {
            let new = with(text, id, "environment", &varied(&said(text, id, "environment")?, value)?)?;
            // Given again, or taken away: no longer one without a value.
            let name = value.split_once('=').map_or(value, |(name, _)| name);
            let unkept = Profiles::parse(&new).of(id).map(Profile::unkept).unwrap_or_default();
            if !unkept.iter().any(|known| known == name) {
                return Ok(new);
            }
            let rest: Vec<String> = unkept.into_iter().filter(|known| known != name).collect();
            return with(&new, id, "secret", &join(&rest));
        }
        "home" => return signs_in_at(text, id, value),
        "sign-in" => return sign_in(text, id, value)?.map_or_else(|| Ok(text.to_owned()), |home| signs_in_at(text, id, &home)),
        // What it may do unasked stands in its arguments.
        "access" => {
            let (agent, _) = named(id).ok_or_else(|| format!("not a profile: {id:?}"))?;
            return with(text, id, "arguments", &access::written(agent, &said(text, id, "arguments")?, value)?);
        }
        _ => {}
    }
    with(text, id, key, value)
}

/// `text` with the profile `id` signing in at `home`. What its environment said
/// of that goes, as it is the last word there and would have it stay as it was.
fn signs_in_at(text: &str, id: &str, home: &str) -> Result<String, String> {
    let (agent, _) = named(id).ok_or_else(|| format!("not a profile: {id:?}"))?;
    let mut new = with(text, id, "home", home)?;
    let Some(variable) = home_variable(agent) else { return Ok(new) };
    let stays = |text: &str| Profiles::parse(text).of(id).and_then(Profile::keeps) != folder(home.trim());
    if stays(&new) {
        new = with(&new, id, "environment", &varied(&said(&new, id, "environment")?, variable)?)?;
    }
    if stays(&new) {
        return Err("HOME in its environment says where it signs in: take that variable away first".into());
    }
    Ok(new)
}

/// The folder Moonship gives the profile `id` for a sign-in of its own,
/// by its agent and name.
pub fn own_home(id: &str) -> String {
    format!("~/.config/moonship/homes/{}", id.replace('@', "-"))
}

/// Whether `home` is one of the folders Moonship gave a profile.
pub fn moonships_home(home: &Path) -> bool {
    folder("~/.config/moonship/homes").is_some_and(|homes| home.parent() == Some(&homes))
}

#[cfg(not(test))]
use crate::store::absent;

/// No unit test looks into the folders of the person who runs it, but only one
/// that has a home of its own.
#[cfg(test)]
fn absent(path: &Path) -> Result<bool, crate::store::Why> {
    if crate::alone::apart() { crate::store::absent(path) } else { Ok(true) }
}

/// The first of the homes `given`, `given-2` and so on that none of `others` is
/// and that is not on the disk. Looked at apart and waited for no longer than a
/// look at a program, so that a disk that does not answer holds nobody who
/// asked, the Core among them.
fn first_free(given: String, others: Vec<PathBuf>) -> Result<String, String> {
    let (tell, told) = std::sync::mpsc::channel();
    let apart = move || {
        let free = (1u64..).map(|n| if n == 1 { given.clone() } else { format!("{given}-{n}") }).find_map(|home| {
            let Some(at) = folder(&home) else { return Some(Ok(home)) };
            match absent(&at) {
                _ if others.contains(&at) => None,
                Ok(free) => free.then_some(Ok(home)),
                // Whoever was signed in there may still be.
                Err(why) => Some(Err(Trouble { path: at, why }.to_string())),
            }
        });
        let _ = tell.send(free);
    };
    if std::thread::Builder::new().name("profile-home".into()).spawn(apart).is_err() {
        return Err("The homes of profiles could not be looked at.".into());
    }
    told.recv_timeout(LOOK).ok().flatten().unwrap_or_else(|| Err("The folder of the homes of profiles did not answer in time: is its disk there?".into()))
}

/// The home that has the profile `id` of `text` sign in as `who` says:
/// none for the agent's usual sign-in; `own` for a folder of its own, which is
/// one that no other profile has and that is not on the disk already: a folder
/// that a profile removed has left may still be signed in, as someone else. No
/// answer where it has one of its own by now, and nothing is to change.
fn sign_in(text: &str, id: &str, who: &str) -> Result<Option<String>, String> {
    let (agent, _) = named(id).ok_or_else(|| format!("not a profile: {id:?}"))?;
    let profiles = Profiles::parse(text);
    match who {
        "" => Ok(Some(String::new())),
        "own" => {
            let others: Vec<PathBuf> = profiles.list.iter().filter(|profile| profile.agent == agent && profile.id() != id).filter_map(Profile::keeps).collect();
            let reads = ["home", "environment"].iter().all(|key| said(text, id, key).is_ok());
            if reads && profiles.of(id).and_then(Profile::keeps).is_some_and(|folder| !others.contains(&folder)) {
                return Ok(None);
            }
            first_free(own_home(id), others).map(Some)
        }
        owner => {
            let theirs = profiles.known(owner).ok_or_else(|| gone(owner))?;
            if theirs.agent != agent {
                return Err(format!("{owner} is a profile of {}, not of {}", theirs.agent.title(), agent.title()));
            }
            theirs.reads()?;
            // Said as that one says it, where its home is what counts there.
            let keeps = theirs.keeps();
            Ok(Some(if theirs.lives() == keeps { theirs.home } else { keeps.map(|folder| folder.to_string_lossy().into_owned()).unwrap_or_default() }))
        }
    }
}

/// The words of `environment` with one variable changed as `variable`
/// says: `NAME=value` takes the place of the first of that name and every
/// other goes, or comes last where there was none; `NAME` takes them away.
fn varied(environment: &str, variable: &str) -> Result<String, String> {
    let name = variable.split_once('=').map_or(variable, |(name, _)| name);
    if name.is_empty() {
        return Err("variable is NAME=value to add or replace one, or NAME to take it away".into());
    }
    let words = crate::settings::words(environment).unwrap_or_default();
    let of = |word: &String| word.split_once('=').map_or(word.as_str(), |(known, _)| known) == name;
    let mut kept: Vec<String> = Vec::new();
    let mut put = false;
    for word in words {
        match of(&word) {
            true if !put && variable.contains('=') => {
                kept.push(variable.to_owned());
                put = true;
            }
            true => {}
            false => kept.push(word),
        }
    }
    if !put && variable.contains('=') {
        kept.push(variable.to_owned());
    }
    Ok(join(&kept))
}

/// The variables the profile `id` of `text` names, those its home makes
/// aside: each once, where it first stands, with the value a Terminal gets,
/// the last of that name.
fn named_values(text: &str, id: &str) -> Result<Vec<(String, String)>, String> {
    named(id).ok_or_else(|| format!("not a profile: {id:?}"))?;
    let Some(profile) = Profiles::parse(text).known(id) else { return Ok(Vec::new()) };
    let mut values: Vec<(String, String)> = Vec::new();
    for (name, value) in profile.variables().into_iter().skip(usize::from(profile.lives().is_some())) {
        match values.iter_mut().find(|(known, _)| *known == name) {
            Some(known) => known.1 = value,
            None => values.push((name, value)),
        }
    }
    Ok(values)
}

/// What a window that shows the profile `id` of `text` is told of its
/// variables, as JSON: each by its name with its value, or, where it may be
/// a key (`hidden`), as hidden. The list every client gets names them
/// alone; this is asked for one profile at a time.
pub fn values(text: &str, id: &str) -> Result<String, String> {
    use crate::json::quoted;
    let mut told: Vec<String> = named_values(text, id)?
        .iter()
        .map(|(name, value)| match hidden(name, value) {
            true => format!(r#"{{"name":{},"hidden":true}}"#, quoted(name)),
            false => format!(r#"{{"name":{},"value":{}}}"#, quoted(name), quoted(value)),
        })
        .collect();
    // Locked by a test build: no value here, to be given again.
    for name in Profiles::parse(text).of(id).map(Profile::unkept).unwrap_or_default() {
        told.push(format!(r#"{{"name":{},"value":"","unkept":true}}"#, quoted(&name)));
    }
    Ok(format!(r#"{{"values":[{}]}}"#, told.join(",")))
}

/// The value of the variable `name` of the profile `id` of `text`, as JSON,
/// whatever its name: asked for that one alone, as its eye is pressed.
pub fn value(text: &str, id: &str, name: &str) -> Result<String, String> {
    use crate::json::quoted;
    let values = named_values(text, id)?;
    let (_, value) = values.iter().find(|(known, _)| known == name).ok_or_else(|| format!("{id} has no variable {name}"))?;
    Ok(format!(r#"{{"name":{},"value":{}}}"#, quoted(name), quoted(value)))
}

/// `text` with the variable `old` of the profile `id` called `new`, where it
/// stands and with its value; every other as it was.
pub fn renamed(text: &str, id: &str, old: &str, new: &str) -> Result<String, String> {
    let (new, old) = (new.trim(), old.trim());
    if new.is_empty() {
        return Err("A variable needs a name, as HTTPS_PROXY.".into());
    }
    variable_name(new)?;
    let environment = said(text, id, "environment")?;
    let words = crate::settings::words(&environment).unwrap_or_default();
    let name_of = |word: &String| word.split_once('=').map_or(word.as_str(), |(name, _)| name).to_owned();
    if !words.iter().any(|word| name_of(word) == old) {
        return Err(format!("{id} has no variable {old}"));
    }
    if new == old {
        return Ok(text.to_owned());
    }
    if words.iter().any(|word| name_of(word) == new) {
        return Err(format!("{new} is set already: give it its value in its own row"));
    }
    let kept: Vec<String> = words.into_iter().map(|word| match word.split_once('=') {
        Some((name, value)) if name == old => format!("{new}={value}"),
        _ => word,
    }).collect();
    with(text, id, "environment", &join(&kept))
}

/// Calls the variable `old` of the profile `id` `new` in the file.
pub fn rename(id: &str, old: &str, new: &str) -> Result<(), String> {
    change(|text| Ok((renamed(text, id, old, new)?, ())))
}

/// Why a profile cannot be set to run `value` on this computer: no file
/// that runs is there. Said when it is set, not at the profile's first
/// start; the file itself may say what it likes.
pub fn runnable(value: &str) -> Result<(), String> {
    let Some(path) = folder(value).filter(|_| !value.is_empty()) else { return Ok(()) };
    looked(value, LOOK, move || {
        use std::os::unix::fs::PermissionsExt;
        matches!(std::fs::metadata(&path), Ok(file) if file.is_file() && file.permissions().mode() & 0o111 != 0)
    })
}

/// How long a look at a program's path is waited for.
const LOOK: std::time::Duration = std::time::Duration::from_millis(500);

/// What `look` found at the path `value`, waited for no longer than
/// `limit`: the look is made apart, so that a path on a disk that is away
/// holds nobody who asked, the Core among them.
fn looked(value: &str, limit: std::time::Duration, look: impl FnOnce() -> bool + Send + 'static) -> Result<(), String> {
    let (tell, told) = std::sync::mpsc::channel();
    let apart = move || {
        let _ = tell.send(look());
    };
    if std::thread::Builder::new().name("profile-program".into()).spawn(apart).is_err() {
        return Err(format!("{value} could not be looked at"));
    }
    match told.recv_timeout(limit) {
        Ok(true) => Ok(()),
        Ok(false) => Err(format!("nothing to run at {value}")),
        Err(_) => Err(format!("{value} did not answer in time: is its disk there?")),
    }
}

/// Changes one line of one profile in the file.
pub fn set(id: &str, key: &str, value: &str) -> Result<(), String> {
    change(|text| Ok((changed(text, id, key, value)?, ())))
}

/// A refusal of what `key` said, beginning with that key, so that whoever
/// asked knows which of its values it is about.
fn about(key: &str, why: &str) -> String {
    if why.starts_with(&format!("{key} ")) { why.to_owned() } else { format!("{key}: {why}") }
}

/// `text` with another profile of `agent` called `name`, made whole as
/// `said` says: each a key `set` takes and its value, or `like` and a
/// profile of that agent, whose all but its name it then has first, the
/// values of its environment and its sign-in too. Its id, and the text;
/// where one value is refused, nothing, and why, beginning with its key.
pub fn made(text: &str, agent: &str, name: &str, said: &[(&str, &str)]) -> Result<(String, String), String> {
    let agent = OFFERED.into_iter().find(|offered| offered.name() == agent).ok_or_else(|| format!("{agent} is no agent: one is {}.", OFFERED.map(Agent::name).join(", ")))?;
    let name = name.trim();
    if name.is_empty() {
        return Err(about("name", "A profile needs a name, as Work."));
    }
    let profiles = Profiles::parse(text);
    let taken: Vec<&str> = profiles.list.iter().filter(|profile| profile.agent == agent).map(|profile| profile.slug.as_str()).collect();
    let id = format!("{}@{}", agent.name(), slug_for(name, &taken));
    let mut new = changed(text, &id, "name", name).map_err(|why| about("name", &why))?;
    for (key, value) in said.iter().filter(|(key, _)| *key == "like").take(1) {
        let like = profiles.known(value).ok_or_else(|| about(key, &gone(value)))?;
        if like.agent != agent {
            return Err(about(key, &format!("{value} is a profile of {}, not of {}", like.agent.title(), agent.title())));
        }
        like.reads().map_err(|why| about(key, &why))?;
        // As it is: a program that has gone since is the request's to
        // change, and only one the request says is looked for.
        // What goes on in its place too, but not its colour, nor whether
        // pickers leave it out: a copy is made to be told apart, and found.
        // A value missing there is missing here.
        for (key, value) in [("program", &like.program), ("home", &like.home), ("arguments", &like.arguments), ("environment", &like.environment), ("secret", &like.secret), ("model", &like.model), ("effort", &like.effort), ("fallback", &like.fallback)] {
            new = with(&new, &id, key, value).map_err(|why| about(key, &why))?;
        }
    }
    for (key, value) in said.iter().filter(|(key, _)| *key != "like") {
        if *key == "name" {
            return Err(about(key, "it is said once, after the agent"));
        }
        new = changed(&new, &id, key, value.trim()).map_err(|why| about(key, &why))?;
    }
    Ok((id, new))
}

/// Takes a profile out of the file.
pub fn remove(id: &str) -> Result<(), String> {
    change(|text| match Profiles::parse(text).of(id) {
        Some(_) => Ok((unfallen(&without(text, id), id), ())),
        None => Err(gone(id)),
    })
}

/// `text` with no profile falling back on `id`, which is gone: each such
/// line goes, the rest as written.
fn unfallen(text: &str, id: &str) -> String {
    let mut text = text.to_owned();
    for profile in Profiles::parse(&text).list.iter().filter(|profile| profile.fallback == id) {
        if let Ok(new) = with(&text, &profile.id(), "fallback", "") {
            text = new;
        }
    }
    text
}

/// Takes Moonship out of the folders the profiles of `old` had their agents
/// keep their own in and those of `new` have none in: nothing of it stays
/// where it starts an agent no longer.
fn left(old: &str, new: &str) {
    let now = Profiles::parse(new);
    let kept = now.homes();
    for (_, agent, folder) in Profiles::parse(old).homes() {
        if now.sure(agent).is_ok() && !kept.iter().any(|(_, known, still)| *known == agent && *still == folder) {
            crate::agents::leave(agent, &folder);
        }
    }
}

/// What runs the agent of profile `id` on this computer, as
/// `Profiles::runs` tells it.
pub fn runs(id: &str) -> Result<String, String> {
    read().runs(id)
}

/// The folders this computer's profiles have their agents keep their own
/// in.
pub fn homes() -> Vec<(String, Agent, PathBuf)> {
    read().homes()
}

/// The folder the profile `id` of this computer has its agent keep its own in:
/// none where it leaves that as it is, or is not there.
pub fn keeps(id: &str) -> Option<PathBuf> {
    read().known(id)?.keeps()
}

/// The agents installed on this computer.
pub fn installed() -> Vec<Agent> {
    let names = crate::directory::available();
    OFFERED.into_iter().filter(|agent| names.iter().any(|name| name == agent.name())).collect()
}

/// What a computer tells with its profiles since 0.26: that it tells the
/// version of each one's agent (`Request::Versions`), which an earlier one
/// does not know and ends the talk at.
pub const VERSIONS: &str = "agentVersions";

/// What a computer tells with its profiles since 0.27: that it makes one
/// whole in one request and like another, signs one in as another by its
/// name, changes one variable alone, refuses a program that is not there,
/// and tells whose sign-in each uses. An earlier one refuses those words.
pub const SETUP: &str = "profileSetup";

/// What a computer tells with its profiles since 0.29: that it keeps what
/// carries a profile on, its fallback, whether pickers show it and its
/// colour, and what a project always starts with. An earlier one refuses
/// those keys and words.
pub const CARRY: &str = "profileCarry";

/// What a computer tells with its profiles that signs one in for a window
/// elsewhere (`sign-in ID [ADDRESS]`): the agent's own sign-in in a Terminal
/// laid aside, which that window shows. An earlier one refuses the word.
pub const SIGN_IN: &str = "profileSignIn";

/// What the Core of a computer can that one of before refuses. The list of
/// projects is written by whoever asks for it, which after an update of
/// Moonship may be of a later version than the Core that runs: it tells
/// these of that Core, as it said them itself, and not of its own version.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Can {
    /// It keeps the updates of its agents (`updates::FLAG`).
    pub updates: bool,
    /// It signs a profile in for a window elsewhere (`SIGN_IN`).
    pub signs: bool,
    /// It brings Moonship up to date (`updates::MOONSHIP`).
    pub moonship: bool,
    /// What it does of itself about newer versions (`updates::itself`); none
    /// from one that does nothing of itself.
    pub itself: Option<crate::updates::itself::Itself>,
}

impl Can {
    /// All of it, as a Core of this version does.
    pub const ALL: Can = Can { updates: true, signs: true, moonship: true, itself: None };
}

impl Profiles {
    /// What a window or a phone is told of the profiles of `installed`: all
    /// but the values of their environments, which may be keys. And what the
    /// Core of this computer `can`.
    pub fn json(&self, installed: &[Agent], can: Can) -> String {
        use crate::json::quoted;
        let offered = self.offered(installed);
        let profiles: Vec<String> = offered.iter().map(|profile| {
            let unkept = profile.unkept();
            let names: Vec<String> = profile.variables().iter().skip(usize::from(profile.lives().is_some())).map(|(name, _)| name).chain(&unkept).map(|name| quoted(name)).collect();
            // Since 0.29, at the end and only where the file says them, so
            // that what an earlier window reads is as it was.
            let mut after = String::new();
            if !profile.fallback.is_empty() {
                after += &format!(r#","fallback":{}"#, quoted(&profile.fallback));
            }
            if profile.is_hidden() {
                after += r#","hidden":true"#;
            }
            if !profile.colour.is_empty() {
                after += &format!(r#","colour":{}"#, quoted(&profile.colour));
            }
            // Since 0.54, what its arguments have it do unasked.
            if let Some(access) = profile.access() {
                after += &format!(r#","access":"{access}""#);
            }
            format!(
                r#"{{"id":{},"agent":{},"title":{},"name":{},"program":{},"home":{},"arguments":{},"environment":[{}],"model":{},"effort":{},"signIn":{},"usageOf":{}{after}}}"#,
                quoted(&profile.id()), quoted(profile.agent.name()), quoted(&profile.title()), quoted(&profile.name), quoted(&profile.program), quoted(&profile.home),
                quoted(&profile.arguments), names.join(","), quoted(&profile.model), quoted(&profile.effort), quoted(&Self::signs_in(&offered, profile).id()), quoted(&Self::reads_as(&offered, profile).id())
            )
        }).collect();
        let file = self.unread.iter().map(|why| format!(r#"{{"problem":{}}}"#, quoted(why)));
        let problems: Vec<String> = file.chain(self.problems.iter().map(|(line, problem)| format!(r#"{{"line":{line},"problem":{}}}"#, quoted(problem)))).collect();
        let Can { updates, signs, moonship, itself } = can;
        let itself = itself.map_or_else(String::new, |itself| itself.json());
        format!(r#"{{"profiles":[{}],"profileProblems":[{}],"{VERSIONS}":true,"{SETUP}":true,"{CARRY}":true,"{SIGN_IN}":{signs},"{}":{updates},"{}":{moonship},{itself}"{}":true}}"#, profiles.join(","), problems.join(","), crate::updates::FLAG, crate::updates::MOONSHIP, crate::mcp_list::asked::HERE)
    }
}

const USAGE: &str = "moonship profiles [--json]\nmoonship profiles add <agent> <name> [like <id>] [<key> <value>]...\nmoonship profiles set <id> <key> [<value>]\nmoonship profiles set <id> variable <NAME>[=<value>]\nmoonship profiles set <id> sign-in [own|<id>]\nmoonship profiles set <id> access [ask|edits|auto|full]\nmoonship profiles set <id> fallback [<id>]\nmoonship profiles set <id> hidden yes|no\nmoonship profiles set <id> colour [<colour>]\nmoonship profiles remove <id>\nmoonship profiles copy <id> --to <computer>\nmoonship profiles always [<folder> [profile <id>|none] [place folder|branch|none]] [--json]\n\nA profile is an agent as you set it up: claude, or claude@work for another.\nIts keys: name, program, home, arguments, environment, model, effort,\nfallback, hidden, colour.\nvariable NAME=value adds or replaces one variable, variable NAME takes it away.\nsign-in: none for the agent's own, own for a folder of its own, or a profile's.\naccess: what its chats and Terminals begin with. ask before edits, accept edits,\nauto, or full access; none for the agent's own. It is kept in its arguments.\nfallback: the profile a start goes to while this one's plan is used up.\nhidden yes leaves it out of every picker; it stays set up and signed in.\ncolour: blue, orange, purple, teal, red, green, pink or yellow.\nalways: what a project starts with in place of the default of all projects, until none.\nlike <id> gives a profile all of that one's but its name, then what follows.\ncopy makes the same profile on a connected computer: its settings, not its\nsign-in, and neither what may be a key nor a path of this one.";

/// Makes another profile of `agent`, called `name`, whole as `said` says
/// (see `made`), in one write or not at all, and tells its id.
pub fn add(agent: &str, name: &str, said: &[String]) -> Result<String, String> {
    if said.len() % 2 == 1 {
        return Err("After its name a profile is said by a key and its value each, as program ~/bin/claude or like claude@work.".into());
    }
    let said: Vec<(&str, &str)> = said.chunks(2).map(|pair| (pair[0].as_str(), pair[1].as_str())).collect();
    change(|text| made(text, agent, name, &said).map(|(id, new)| (new, id)))
}

/// What a window or a phone asks of this computer's profiles, in the words
/// of the command: none to be told them, or `add AGENT NAME [KEY VALUE]…`,
/// `set ID KEY [VALUE]`, `remove ID` to change one first. The profiles after it, as
/// JSON; of a profile added, its id as well.
pub fn asked(words: &[String]) -> Result<String, String> {
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let added = match words.as_slice() {
        [] => None,
        ["add", agent, name, said @ ..] => Some(add(agent, name, &said.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>())?),
        ["set", id, key] => set(id, key, "").map(|()| None)?,
        ["set", id, key, value] => set(id, key, value.trim()).map(|()| None)?,
        ["remove", id] => remove(id).map(|()| None)?,
        // Since 0.28, for a window that shows the profile: what its
        // variables hold, one by one where a name looks like a key's, and a
        // variable called anew. An earlier Moonship refuses these words.
        ["values", id] => return values(&text()?, id),
        ["value", id, name] => return value(&text()?, id, name),
        ["rename", id, old, new] => rename(id, old, new).map(|()| None)?,
        // Since 0.29: what a project always starts with, told or set. An
        // earlier Moonship refuses these words.
        ["always", rest @ ..] => return always(rest),
        // Where the list of MCP servers is, and with `access`
        // whether who asks may change it, by the table beside `who`, which
        // refused a program before this. The list itself is answered beside
        // the Core (`mcp_list::asked`): agents' own files are read for it, and
        // a try takes seconds. The far end of a connection from before an
        // update alone hands a word of it on.
        ["mcp-access" | "mcp-place"] => return Ok(crate::mcp_list::path().map(|path| path.to_string_lossy().into_owned()).unwrap_or_default()),
        // The browser's profiles, which are another thing by the same name:
        // which there are here and which agents may use each. An earlier
        // Moonship refuses these words.
        ["browser", words @ ..] => return crate::app::browser_profiles::asked(words),
        ["mcp", ..] => return Err("Moonship on that computer was updated while it was connected: reconnect it to see its MCP servers.".into()),
        _ => return Err(UNKNOWN.into()),
    };
    let told = read().json(&installed(), Can::ALL);
    // The file they are in: who shows them to a person on this computer reads that one.
    let file = path().map(|path| path.to_string_lossy().into_owned()).unwrap_or_default();
    let added = added.map(|id| format!(r#""added":{},"#, crate::json::quoted(&id))).unwrap_or_default();
    // Its home, as this computer knows it: who shows a path of it writes
    // what lies under it from ~.
    let home = std::env::var("HOME").ok().filter(|home| home.starts_with('/')).unwrap_or_default();
    Ok(format!(r#"{{{added}"file":{},"home":{},{}"#, crate::json::quoted(&file), crate::json::quoted(&home), &told[1..]))
}

/// The project a folder is in, by its main checkout's folder.
fn project_root(folder: &str) -> String {
    crate::projects::setup::root_of(folder).unwrap_or_else(|| folder.trim_end_matches('/').to_owned())
}

/// What the projects always start with, as `always_json` tells it, after
/// `words` changed one: none to be told all, `FOLDER` to be told that
/// project's, `FOLDER KEY [VALUE]` to set its `profile` or `place`.
pub fn always(words: &[&str]) -> Result<String, String> {
    use crate::projects::started;
    let root = match words {
        [] => None,
        [folder, ..] if !folder.starts_with('/') => return Err("Name a project by its folder's full path.".into()),
        [folder, said @ ..] => {
            let root = project_root(folder);
            // Each key with its value; one said alone is taken off.
            for pair in said.chunks(2) {
                if let [key, value @ ..] = pair {
                    started::always(&root, key, value.first().copied().unwrap_or_default())?;
                }
            }
            Some(root)
        }
    };
    Ok(started::always_json(&started::load(), root.as_deref()))
}

/// What `always` tells, as lines a person reads: each project's folder,
/// then what it always starts with under it.
fn always_lines(told: &str) -> String {
    let Some(told) = crate::json::parse(told) else { return String::new() };
    let rows = match told.get("always").map(|rows| &rows.kind) {
        Some(crate::json::Kind::Array(rows)) => rows.as_slice(),
        _ => &[],
    };
    let mut lines = String::new();
    for row in rows {
        let said = |key: &str| row.get(key).and_then(crate::json::Value::as_str).unwrap_or_default().to_owned();
        lines += &said("root");
        lines.push('\n');
        for key in ["profile", "place"] {
            if !said(key).is_empty() {
                lines += &format!("  {key} = {}\n", said(key));
            }
        }
    }
    lines
}

/// The same asked of a Core, which reads and writes its own file: the one
/// of another computer, or the one that runs here, whose file may be
/// another than this command's own environment names. What it tells, as
/// JSON; none where no Core runs here.
fn of_the_core(args: &[&str]) -> Result<Option<String>, String> {
    let words = match args {
        [] | ["--json"] => Vec::new(),
        ["add" | "set" | "remove" | "always", ..] => args.iter().map(|word| (*word).to_owned()).collect(),
        _ => return Err(USAGE.into()),
    };
    told_by_the_core(&crate::wire::Request::Profiles { words })
}

/// A word of what a Core told.
fn word_of(told: &str, name: &str) -> Option<String> {
    crate::json::parse(told).and_then(|told| told.get(name).and_then(crate::json::Value::as_str).map(str::to_owned))
}

/// What a Moonship answers to words of profiles it does not know: one of
/// before 0.28 to those that ask what a profile's variables hold.
pub const UNKNOWN: &str = "This Moonship does not know that of profiles.";

pub(crate) const OLDER: &str = "The Moonship on that computer is older and knows no profiles: update it.";

/// What the Core that runs here, or the computer chosen, tells to `request`:
/// none where no Core runs here.
pub(crate) fn told_by_the_core(request: &crate::wire::Request) -> Result<Option<String>, String> {
    use crate::wire::Reply;
    // An earlier Moonship ends the talk at a request it does not know.
    let answer = match crate::cli::ask_running(request) {
        Err(error) if matches!(error.kind(), std::io::ErrorKind::UnexpectedEof | std::io::ErrorKind::BrokenPipe | std::io::ErrorKind::ConnectionReset) => return Err(OLDER.into()),
        answer => answer.map_err(|e| e.to_string())?,
    };
    match answer {
        Some(Reply::Text { text }) => Ok(Some(text)),
        Some(Reply::Failed { reason }) if reason == "malformed request" => Err(OLDER.into()),
        Some(Reply::Failed { reason }) => Err(reason),
        Some(_) => Err("That computer did not answer.".into()),
        None => Ok(None),
    }
}

/// `moonship profiles`: tells the profiles of this computer as their file
/// says them, with each problem in it, or changes one. Whether all is well.
pub fn run(args: &[&str]) -> Result<bool, String> {
    if let ["copy", id, "--to", to] | ["copy", "--to", to, id] = args {
        return elsewhere::copy(id, to).map(|()| true);
    }
    let remote = crate::bridge::selected().is_some();
    // `always … --json` tells the same as JSON, for programs.
    let json = matches!(args, ["always", .., "--json"]);
    let args = if json { &args[..args.len() - 1] } else { args };
    let always_said = |told: &str| if json { println!("{told}") } else { print!("{}", always_lines(told)) };
    // A project named from here, as `projects setup` takes it.
    let absolute;
    let mut owned: Vec<&str>;
    let args = match args {
        ["always", folder, rest @ ..] if !remote && !folder.starts_with('/') => {
            let cwd = std::env::current_dir().map_err(|_| "Cannot find the current folder.")?;
            absolute = cwd.join(folder).to_str().ok_or("Choose a UTF-8 folder name.")?.to_owned();
            owned = vec!["always", absolute.as_str()];
            owned.extend_from_slice(rest);
            owned.as_slice()
        }
        args => args,
    };
    // A Core that runs is asked: the file is the one it reads, and who
    // lists this computer's agents hears of a change at once.
    let Some(told) = of_the_core(args)? else {
        // Where no Core runs, the file is written here: by a person only,
        // by the same check as the Core's.
        let cannot = match args {
            ["add" | "set" | "remove", ..] => Some("change a profile"),
            ["always", _, _, ..] => Some("change what a project starts with"),
            _ => None,
        };
        if let Some(cannot) = cannot.filter(|_| !remote) {
            crate::who::told(Some(std::process::id())).refuse(cannot)?;
        }
        return if remote {
            Err("That computer did not answer.".into())
        } else if let ["always", rest @ ..] = args {
            always(rest).map(|told| {
                always_said(&told);
                true
            })
        } else {
            here(args, path())
        };
    };
    match args.first() {
        Some(&"add") => println!("{}", word_of(&told, "added").unwrap_or_default()),
        Some(&"always") => always_said(&told),
        Some(&"--json") => println!("{told}"),
        // Another computer's file is not this one's to read: as it tells it.
        None if remote => println!("{told}"),
        None => return here(args, word_of(&told, "file").filter(|file| !file.is_empty()).map(PathBuf::from)),
        _ => {}
    }
    Ok(true)
}

/// The command where no Core runs, and what it lists of the file `path`.
fn here(args: &[&str], path: Option<PathBuf>) -> Result<bool, String> {
    match args {
        [] => {
            let path = path.ok_or("no profiles file: neither MOONSHIP_SETTINGS nor HOME is set")?;
            let held = Store::new(&path).read().map_err(|trouble| unread(&trouble))?;
            let profiles = Profiles::parse(&text_of(held.as_deref()));
            println!("# {}{}", path.display(), if held.is_some() { "" } else { " (there is none: every agent as it is installed)" });
            for profile in profiles.offered(&installed()) {
                println!("\n[{}]", profile.id());
                for key in KEYS {
                    let value = profile.said(key);
                    if !value.is_empty() {
                        println!("{key} = {value}");
                    }
                }
            }
            for problem in &profiles.problems {
                eprintln!("{}", crate::settings::told(&path, problem));
            }
            Ok(profiles.problems.is_empty())
        }
        ["--json"] => {
            println!("{}", read().json(&installed(), Can::ALL));
            Ok(true)
        }
        ["add", agent, name, said @ ..] => add(agent, name, &said.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>()).map(|id| {
            println!("{id}");
            true
        }),
        ["set", id, key] => set(id, key, "").map(|()| true),
        ["set", id, key, value] => set(id, key, value.trim()).map(|()| true),
        ["remove", id] => remove(id).map(|()| true),
        _ => Err(USAGE.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    const FILE: &str = "# mine\n[claude]\narguments = --chrome\nmodel = fable\n\n[claude@work]\nname = Work\nhome = /homes/work\nenvironment = HTTPS_PROXY=http://proxy:8080 NOTE=\"two words\"\n\n[codex@yolo]\nprogram = /opt/codex/bin/codex-next\narguments = --yolo -c 'a=\"b c\"'\n\n[pi@quick]\nmodel = small\n";

    #[test]
    fn a_file_gives_its_profiles_and_tells_what_it_does_not_understand() {
        let profiles = Profiles::parse(FILE);
        assert_eq!(profiles.problems, []);
        assert_eq!(profiles.list.iter().map(Profile::id).collect::<Vec<_>>(), ["claude", "claude@work", "codex@yolo", "pi@quick"]);
        assert_eq!(profiles.of("claude@work").unwrap().title(), "Claude Code · Work");
        assert_eq!(profiles.of("codex@yolo").unwrap().title(), "Codex · yolo");
        assert_eq!(profiles.of("claude").unwrap().title(), "Claude Code");
        assert_eq!(crate::settings::words(&profiles.of("codex@yolo").unwrap().arguments).unwrap(), ["--yolo", "-c", "a=\"b c\""]);
        assert_eq!(profiles.of("claude@work").unwrap().variables(), [("CLAUDE_CONFIG_DIR".to_owned(), "/homes/work".to_owned()), ("HTTPS_PROXY".into(), "http://proxy:8080".into()), ("NOTE".into(), "two words".into())]);

        let odd = Profiles::parse("model = x\n[gpt]\nname = a\n[claude@Work]\n[claude]\nhome = relative\nspeed = fast\nnoise\narguments = 'open\nenvironment = 1A=b\nenvironment = MOONSHIP_TERMINAL=1\n[claude]\n[pi@a]\nhome = /x\nmodel = two words\n");
        let lines: Vec<usize> = odd.problems.iter().map(|(line, _)| *line).collect();
        assert_eq!(lines, [1, 2, 4, 6, 7, 8, 9, 10, 11, 12, 14, 15], "{:#?}", odd.problems);
        assert!(odd.problems[3].1.contains("full path"), "{:?}", odd.problems[3]);
        assert!(odd.problems[10].1.contains("Claude Code and Codex"), "{:?}", odd.problems[10]);
        // What would be said or picked anew on every start, and what is the Terminal's.
        for (agent, key, value, why) in [
            (Agent::Claude, "arguments", "fix the tests --chrome", "on every start"),
            (Agent::Codex, "arguments", "resume --last", "on every start"),
            (Agent::Claude, "arguments", "--chrome --resume abc", "picks the conversation"),
            (Agent::Claude, "arguments", "--session-id=abc", "picks the conversation"),
            (Agent::Pi, "arguments", "-c", "picks the conversation"),
            (Agent::Claude, "environment", "TERM=dumb", "the Terminal's own"),
            (Agent::Codex, "environment", "TMUX=1", "the Terminal's own"),
        ] {
            assert!(check(agent, key, value).is_err_and(|problem| problem.contains(why)), "{key} = {value}: {:?}", check(agent, key, value));
        }
        // Codex's -c is a setting of its own, and a home may be any variable.
        assert_eq!(check(Agent::Codex, "arguments", "-c model=\"o\" --yolo"), Ok(()));
        assert_eq!(check(Agent::Antigravity, "environment", "HOME=/homes/other GEMINI_API_KEY=k"), Ok(()));
        // What was understood still counts, and each is there; but what does
        // not say whose it is starts nothing, by the first line that should.
        assert_eq!(odd.list.iter().map(Profile::id).collect::<Vec<_>>(), ["claude", "pi@a"]);
        assert_eq!(odd.list.iter().map(|profile| profile.unread.as_ref().unwrap().0).collect::<Vec<_>>(), [6, 14]);
        assert!(!odd.list[0].plain());
    }

    #[test]
    fn a_profile_whose_line_does_not_read_starts_nothing_and_says_which_line() {
        let refused = |all: &Profiles, through: Option<Through>, words: &[&str], opener: &str| all.start(&argv(words), through, opener).unwrap_err();
        for line in ["home = work", "program = claude-next", "arguments = 'open", "environment = 1A=b", "environment = A=\u{fffd}", "home /homes/work", "[claude@other", "[claude@other\nhome = /homes/other"] {
            let text = format!("[claude@work]\nname = Work\n{line}\n\n[claude@home]\nhome = /homes/home\n");
            let all = Profiles::parse(&text);
            assert_eq!(all.problems.len(), 1, "{line}: {:?}", all.problems);
            if line.starts_with('[') {
                // It begins another, whose home is not that of the one before it.
                assert_eq!(all.start(&argv(&["claude@work"]), None, "").unwrap().unwrap().keeps, None, "{line}");
                continue;
            }
            // By its word, as its chat, for what stands in for its Terminal,
            // and as a Helper in it.
            let why = refused(&all, None, &["claude@work"], "");
            assert!(why.starts_with("Claude Code · Work starts nothing: line 3 of ") && why.ends_with("Correct it there or on the Agents page."), "{line}: {why}");
            for (through, words, opener) in [(None, &["chat:claude@work"][..], ""), (Some(Through::plain("claude@work")), &["/bin/sh"], ""), (None, &["claude"], "claude@work"), (None, &["/usr/bin/claude"], "claude@work")] {
                assert_eq!(refused(&all, through, words, opener), why, "{words:?}");
            }
            assert_eq!(all.runs("claude@work").unwrap_err(), why);
            assert_eq!(changed(&text, "claude@home", "sign-in", "claude@work").unwrap_err(), why);
            assert_eq!(made(&text, "claude", "New", &[("like", "claude@work")]).unwrap_err(), format!("like: {why}"));
            assert!(all.sure(Agent::Claude).is_err() && all.sure(Agent::Codex).is_ok());
            // The others start, and it does too once that line is said anew.
            assert!(all.start(&argv(&["claude@home"]), None, "").unwrap().is_some());
            if let Some((key, _)) = line.split_once(" = ") {
                let mended = changed(&text, "claude@work", key, "").unwrap();
                assert!(Profiles::parse(&mended).start(&argv(&["claude@work"]), None, "").unwrap().is_some(), "{mended}");
            }
        }
        // What says nothing of whose it is holds up no start, as a later
        // Moonship may write more than this one knows.
        for line in ["speed = fast", "model = two words", "colour = mauve", "hidden = perhaps", "fallback = work"] {
            let all = Profiles::parse(&format!("[claude@work]\n{line}\nhome = /homes/work\n"));
            let start = all.start(&argv(&["claude@work"]), None, "").unwrap().unwrap();
            assert_eq!((all.problems.len(), start.keeps.as_deref()), (1, Some(Path::new("/homes/work"))), "{line}");
        }
    }

    #[test]
    fn a_part_of_a_line_that_does_not_read_is_not_changed() {
        let text = "[claude@work]\nenvironment = KEY=1 '\narguments = --chrome '\n";
        assert!(changed(text, "claude@work", "variable", "NOTE=x").is_err());
        assert!(renamed(text, "claude@work", "KEY", "TOKEN").is_err());
        assert!(changed(text, "claude@work", "access", "full").is_err());
        // The whole of it may be said anew.
        let anew = changed(text, "claude@work", "environment", "KEY=2").unwrap();
        assert_eq!(anew, text.replace("KEY=1 '", "KEY=2"));
    }

    #[test]
    fn a_line_said_twice_is_changed_where_it_counts() {
        let text = "[codex@work]\nhome = /old\nmodel = a\nhome = /current\n# home = /note\n\n[codex]\nhome = /other\n";
        let home = |text: &str| Profiles::parse(text).of("codex@work").unwrap().home.clone();
        assert_eq!(home(text), "/current");
        let new = changed(text, "codex@work", "home", "/new").unwrap();
        assert_eq!((home(&new).as_str(), new), ("/new", text.replace("home = /old\n", "").replace("/current", "/new")));
        let none = changed(text, "codex@work", "sign-in", "").unwrap();
        assert_eq!((home(&none).as_str(), none), ("", text.replace("home = /old\n", "").replace("home = /current\n", "")));
    }

    #[test]
    fn a_sign_in_that_is_chosen_is_the_one_it_has_whatever_its_environment_said() {
        let text = "[codex@studio]\nhome = /studio\n\n[codex@copy]\nhome = /studio\nenvironment = CODEX_HOME=/studio KEY=1\n\n[codex@lab]\nenvironment = HOME=/lab\n";
        let keeps = |who: &str, key: &str, value: &str| changed(text, who, key, value).map(|text| Profiles::parse(&text).of(who).unwrap().keeps().map(|folder| folder.to_string_lossy().into_owned()));
        let own = keeps("codex@copy", "sign-in", "own").unwrap().unwrap();
        assert!(own.ends_with("/.config/moonship/homes/codex-copy"), "{own}");
        assert_eq!(keeps("codex@copy", "sign-in", "codex").unwrap(), None);
        assert_eq!(keeps("codex@copy", "sign-in", "codex@lab").unwrap().as_deref(), Some("/lab/.codex"));
        assert_eq!(keeps("codex@copy", "home", "/mine").unwrap().as_deref(), Some("/mine"));
        // Its other variables stay, and one that is not Moonship's to take is named.
        assert!(changed(text, "codex@copy", "sign-in", "own").unwrap().contains("environment = KEY=1\n"));
        assert_eq!(keeps("codex@lab", "sign-in", "codex").unwrap_err(), "HOME in its environment says where it signs in: take that variable away first");
        assert_eq!(keeps("codex@lab", "sign-in", "codex@studio").unwrap().as_deref(), Some("/studio"));
    }

    #[test]
    fn a_profile_that_is_gone_is_never_its_agent_as_installed() {
        let all = Profiles::parse(FILE);
        let gone = "There is no profile called claude@gone on this computer.";
        assert_eq!(all.start(&argv(&["claude"]), None, "claude@gone").unwrap_err(), gone);
        assert_eq!(all.alone(Agent::Claude, "claude@gone").unwrap_err(), gone);
        // Another agent's is nothing to it.
        assert_eq!(all.start(&argv(&["claude"]), None, "codex@gone").unwrap().unwrap().id, "claude");
        // Its chat is opened to be read, and hears whose it was alone.
        for words in [&["/app/moonship", "chat", "--open", "0123"][..], &["/bin/sh", "-c", "…", "/bin/zsh", "/app/moonship", "chat", "--open", "0123"]] {
            let chat = all.start(&argv(words), Some(Through::plain("claude@gone")), "").unwrap().unwrap();
            assert_eq!((chat.id.as_str(), chat.argv, chat.env, chat.keeps), ("claude@gone", argv(words), vec![(VARIABLE.to_owned(), "claude@gone".to_owned())], None));
        }
        assert_eq!(all.gives("codex"), []);
        assert_eq!(all.gives("claude@work"), all.of("claude@work").unwrap().environment());
    }

    #[test]
    fn a_start_through_a_profile_runs_its_program_with_its_words_in_its_home() {
        let profiles = Profiles::parse(FILE);
        let start = |words: &[&str]| profiles.start(&argv(words), None, "");
        // Another account: the agent by its own word, in the profile's home.
        let work = start(&["claude@work", "--resume", "abc"]).unwrap().unwrap();
        assert_eq!((work.id.as_str(), work.home.as_deref()), ("claude@work", Some(std::path::Path::new("/homes/work"))));
        assert_eq!(work.argv, ["claude", "--resume", "abc"]);
        assert_eq!(work.env.last().unwrap(), &(KEEP.to_owned(), "CLAUDE_CONFIG_DIR,HTTPS_PROXY,NOTE".to_owned()));
        assert!(work.env.contains(&(VARIABLE.to_owned(), "claude@work".to_owned())) && work.env.contains(&("CLAUDE_CONFIG_DIR".to_owned(), "/homes/work".to_owned())));
        assert!(!work.env.iter().any(|(name, _)| name == PROGRAM || name == ARGUMENTS));
        // The agent as it is installed, where its own profile adds to it:
        // named by its word, or by the path its program was found at.
        let plain = start(&["claude"]).unwrap().unwrap();
        assert_eq!((plain.id.as_str(), plain.argv, plain.home), ("claude", argv(&["claude", "--model", "fable"]), None));
        assert!(plain.env.contains(&(ARGUMENTS.to_owned(), "--chrome".to_owned())));
        let pinned = start(&["/usr/local/bin/claude", "--resume", "abc"]).unwrap().unwrap();
        assert_eq!((pinned.id.as_str(), pinned.argv, pinned.env), ("claude", argv(&["/usr/local/bin/claude", "--resume", "abc"]), plain.env));
        // A program of its own and its words go with the Terminal.
        let yolo = start(&["codex@yolo", "fix it"]).unwrap().unwrap();
        assert_eq!(yolo.argv, ["codex", "fix it"]);
        assert!(yolo.env.contains(&(PROGRAM.to_owned(), "/opt/codex/bin/codex-next".to_owned())) && yolo.env.contains(&(ARGUMENTS.to_owned(), "--yolo -c 'a=\"b c\"'".to_owned())));
        // As a chat, and Antigravity's by the word a chat has for it.
        let chat = start(&["chat:claude@work", "--model", "fable"]).unwrap().unwrap();
        assert_eq!(chat.argv, ["chat:claude", "--model", "fable"]);
        assert!(chat.env.contains(&(VARIABLE.to_owned(), "claude@work".to_owned())));
        // One that adds nothing to the environment is still told which it is.
        let quick = start(&["pi@quick"]).unwrap().unwrap();
        assert_eq!((quick.argv, quick.env), (argv(&["pi", "--model", "small"]), vec![(VARIABLE.to_owned(), "pi@quick".to_owned()), (KEEP.to_owned(), String::new())]));
        // One that says nothing but its name changes nothing of the start, and is still its own.
        let named = Profiles::parse("[codex@b]\nname = B\n[codex]\nname = Mine\n");
        assert_eq!(named.start(&argv(&["codex@b"]), None, "").unwrap().unwrap().argv, ["codex"]);
        assert_eq!(named.start(&argv(&["codex"]), None, ""), Ok(None));
        // Every agent that may have one is started by the launcher, which reads it.
        assert!(OFFERED.into_iter().all(|agent| crate::agents::launched(agent.name())));
        // Untouched: an agent without a profile, by its word or its path,
        // a shell, another program, and a chat with one.
        for words in [&["codex"][..], &["/opt/homebrew/bin/codex", "resume"], &["/bin/zsh", "-l"], &["/usr/local/bin/claude-next"], &["chat:antigravity"], &["chat:codex"], &[]] {
            assert_eq!(start(words), Ok(None), "{words:?}");
        }
        assert_eq!(start(&["claude@gone"]), Err("There is no profile called claude@gone on this computer.".to_owned()));
        assert_eq!(start(&["claude@"]).unwrap_err(), "There is no profile called claude@ on this computer.");
        assert_eq!(start(&["chat:codex@gone"]).unwrap_err(), "There is no profile called codex@gone on this computer.");
    }

    #[test]
    fn what_stands_in_for_a_terminal_and_what_a_terminal_opens_go_on_in_its_profile() {
        let profiles = Profiles::parse(FILE);
        // A conversation resumed after a reboot, or the same as a chat:
        // whatever the words are.
        let resumed = argv(&["/bin/sh", "-c", "…", "/bin/zsh", "/app/moonship", "exec-agent", "claude", "--resume", "abc"]);
        let work = profiles.start(&resumed, Some(Through::plain("claude@work")), "").unwrap().unwrap();
        assert_eq!((work.id.as_str(), &work.argv), ("claude@work", &resumed));
        assert!(work.env.contains(&("CLAUDE_CONFIG_DIR".to_owned(), "/homes/work".to_owned())));
        // The profile is gone since: nothing goes on in another account. A
        // chat is opened to be read, and is told which one is gone.
        assert_eq!(profiles.start(&resumed, Some(Through::plain("claude@gone")), ""), Err("Its profile claude@gone was removed.".to_owned()));
        for opens in [&["/app/moonship", "chat", "--open", "0123"][..], &["/bin/sh", "-c", "…", "/bin/zsh", "/app/moonship", "chat", "--open", "0123"], &["/app/moonship", "chat", "--begin", "0123"]] {
            let chat = profiles.start(&argv(opens), Some(Through::plain("claude@gone")), "").unwrap().unwrap();
            assert_eq!((chat.id.as_str(), &chat.argv, chat.env), ("claude@gone", &argv(opens), vec![(VARIABLE.to_owned(), "claude@gone".to_owned())]));
        }
        // A Helper of the same agent works in its opener's home, by word or by path.
        for words in [&["claude", "-p"][..], &["/usr/local/bin/claude", "-p"], &["chat:claude"]] {
            assert_eq!(profiles.start(&argv(words), None, "claude@work").unwrap().unwrap().id, "claude@work", "{words:?}");
        }
        // Another agent does not, and a profile named is the one meant.
        assert_eq!(profiles.start(&argv(&["codex"]), None, "claude@work"), Ok(None));
        assert_eq!(profiles.start(&argv(&["codex@yolo"]), None, "claude@work").unwrap().unwrap().id, "codex@yolo");
        assert_eq!(profiles.start(&argv(&["claude"]), None, "codex@yolo").unwrap().unwrap().id, "claude");
    }

    #[test]
    fn a_profile_starts_with_its_model_and_effort_where_the_start_names_none() {
        let profiles = Profiles::parse("[claude]\nmodel = fable\neffort = high\n[codex@deep]\nmodel = gpt-6\neffort = xhigh\n[pi@slow]\neffort = high\n[agy@fast]\nmodel = flash-low\n");
        let start = |words: &[&str]| profiles.start(&argv(words), None, "").unwrap().unwrap().argv;
        // Each agent's own words, before those of the start.
        assert_eq!(start(&["claude", "--chrome"]), ["claude", "--model", "fable", "--effort", "high", "--chrome"]);
        assert_eq!(start(&["codex@deep"]), ["codex", "--model", "gpt-6", "-c", "model_reasoning_effort=\"xhigh\""]);
        assert_eq!(start(&["pi@slow"]), ["pi", "--thinking", "high"]);
        assert_eq!(start(&["agy@fast"]), ["agy", "--model", "flash-low"]);
        // Antigravity names each level of a model as a model of its own.
        let levels = Profiles::parse("[agy]\nmodel = pro\neffort = high\n");
        assert_eq!(levels.start(&argv(&["agy"]), None, "").unwrap().unwrap().argv, ["agy", "--model", "pro-high", "--effort", "high"]);
        assert_eq!(levels.start(&argv(&["chat:antigravity"]), None, "").unwrap().unwrap().argv, ["chat:antigravity", "--model", "pro-high", "--effort", "high"]);
        // A chat of one of its profiles is asked for by either of its names.
        for word in ["chat:antigravity@fast", "chat:agy@fast"] {
            let made = profiles.start(&argv(&[word]), None, "").unwrap().unwrap();
            assert_eq!((made.id.as_str(), &made.argv), ("agy@fast", &argv(&["chat:antigravity", "--model", "flash-low"])), "{word}");
        }
        // A chat takes them as a chat does.
        assert_eq!(start(&["chat:claude"]), ["chat:claude", "--model", "fable", "--effort", "high"]);
        assert_eq!(start(&["chat:codex@deep", "--first", "hello"]), ["chat:codex", "--model", "gpt-6", "--effort", "xhigh", "--first", "hello"]);
        // What the start says is the last word, and a conversation taken up again has its own.
        assert_eq!(start(&["claude", "--model", "opus"]), ["claude", "--model", "opus"]);
        assert_eq!(start(&["claude", "--model=opus"]), ["claude", "--model=opus"]);
        assert_eq!(start(&["chat:claude", "--model", "opus"]), ["chat:claude", "--model", "opus"]);
        assert_eq!(start(&["claude", "--resume", "abc"]), ["claude", "--resume", "abc"]);
        assert_eq!(start(&["chat:claude", "--resume", "abc"]), ["chat:claude", "--resume", "abc"]);
        assert_eq!(start(&["codex@deep", "resume", "abc"]), ["codex", "resume", "abc"]);
        // Nor does what stands in for a Terminal get them: it goes on as it was.
        let resumed = argv(&["/bin/sh", "-c", "…"]);
        assert_eq!(profiles.start(&resumed, Some(Through::plain("claude")), "").unwrap().unwrap().argv, resumed);
    }

    #[test]
    fn a_start_said_in_moonships_words_takes_a_model_an_effort_and_arguments_of_its_own() {
        let profiles = Profiles::parse("[claude@work]\narguments = --chrome\nmodel = opus\neffort = low\n[agy]\nmodel = pro\neffort = high\n");
        let start = |words: &[&str]| profiles.start(&argv(words), None, "");
        // The agent's own program: the model and effort in its own words,
        // and what follows -- as the arguments of this start.
        let made = start(&["agent:claude@work", "--model", "fable", "--effort", "high", "--", "--add-dir", "/a b", "--verbose"]).unwrap().unwrap();
        assert_eq!(made.argv, ["claude", "--model", "fable", "--effort", "high"]);
        assert_eq!(made.extras, "--add-dir '/a b' --verbose");
        assert!(made.env.contains(&(ARGUMENTS.to_owned(), "--chrome --add-dir '/a b' --verbose".to_owned())), "{:?}", made.env);
        // Said as it is already, or not at all, it starts as the profile says.
        for words in [&["agent:claude@work", "--model", "opus", "--effort", "low"][..], &["agent:claude@work"]] {
            let same = start(words).unwrap().unwrap();
            assert_eq!((same.argv, same.extras.as_str()), (argv(&["claude", "--model", "opus", "--effort", "low"]), ""));
        }
        // A model alone is chosen with no effort.
        assert_eq!(start(&["agent:claude@work", "--model", "fable"]).unwrap().unwrap().argv, ["claude", "--model", "fable"]);
        // No model, said as an empty word, is the agent's own choice for
        // this start: it is told neither. A line that is refused beside it
        // makes nothing.
        for (first, told) in [("agent:claude@work", "claude"), ("chat:claude@work", "chat:claude"), ("agent:claude", "claude")] {
            assert_eq!(start(&[first, "--model", ""]).unwrap().unwrap().argv, [told]);
        }
        assert!(start(&["agent:claude@work", "--model", "", "--arguments", "fix it"]).is_err());
        // An agent the file says nothing of is its own profile.
        let codex = start(&["agent:codex", "--model", "gpt-6", "--effort", "xhigh", "--", "--search"]).unwrap().unwrap();
        assert_eq!((codex.id.as_str(), codex.extras.as_str()), ("codex", "--search"));
        assert_eq!(codex.argv, ["codex", "--model", "gpt-6", "-c", "model_reasoning_effort=\"xhigh\""]);
        // A chat keeps its own words, and takes the same.
        let chat = start(&["chat:claude@work", "--model", "fable", "--first", "hello", "--", "--add-dir", "/x"]).unwrap().unwrap();
        assert_eq!(chat.argv, ["chat:claude", "--model", "fable", "--first", "hello"]);
        assert_eq!(chat.extras, "--add-dir /x");
        // First words of -- are words, and a chat says itself what it does not take.
        let dashes = start(&["chat:claude@work", "--first", "--"]).unwrap().unwrap();
        assert_eq!((dashes.argv, dashes.extras.as_str()), (argv(&["chat:claude", "--model", "opus", "--effort", "low", "--first", "--"]), ""));
        assert_eq!(start(&["chat:claude@work", "--first", "a", "b"]).unwrap().unwrap().argv, ["chat:claude", "--model", "opus", "--effort", "low", "--first", "a", "b"]);
        // A conversation taken up again is told the model it is given.
        let again = start(&["chat:claude@work", "--model", "fable", "--resume", "0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d"]).unwrap().unwrap();
        assert_eq!(again.argv, ["chat:claude", "--model", "fable", "--resume", "0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d"]);
        assert_eq!(start(&["chat:claude@work", "--resume", "0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d"]).unwrap().unwrap().argv.len(), 3);
        // So is a copy of a chat, which goes on with what was chosen there;
        // what another agent continues starts as this profile says.
        let copy = ["chat:claude@work", "--from", "0b9a6c1e", "--at", "i4"];
        let went = |more: &[&str]| start(&[&copy[..], more].concat()).unwrap().unwrap().argv;
        assert_eq!(went(&["--as", "side"]), ["chat:claude", "--from", "0b9a6c1e", "--at", "i4", "--as", "side"]);
        assert_eq!(went(&["--as", "continue"]), ["chat:claude", "--model", "opus", "--effort", "low", "--from", "0b9a6c1e", "--at", "i4", "--as", "continue"]);
        let plain = start(&["chat:codex", "--model", "gpt-6"]).unwrap().unwrap();
        assert_eq!((plain.id.as_str(), plain.argv), ("codex", argv(&["chat:codex", "--model", "gpt-6"])));
        // Antigravity: the model and its level are kept apart and told as
        // one name, whichever way they were said.
        for said in [["agent:agy", "--model", "flash", "--effort", "low"], ["agent:agy", "--model", "flash-low", "--effort", "low"]] {
            assert_eq!(start(&said).unwrap().unwrap().argv, ["agy", "--model", "flash-low", "--effort", "low"]);
        }
        assert_eq!(start(&["agent:agy"]).unwrap().unwrap().argv, ["agy", "--model", "pro-high", "--effort", "high"]);
        assert_eq!(start(&["chat:antigravity", "--model", "pro-high", "--effort", "high"]).unwrap().unwrap().argv, ["chat:antigravity", "--model", "pro-high", "--effort", "high"]);
        // Or as one line, as it was typed: kept with its quotes and its ~,
        // which the computer that starts the agent splits and makes its home.
        let line = start(&["agent:claude@work", "--model", "fable", "--effort", "high", "--arguments", " --add-dir '~/x y' --verbose "]).unwrap().unwrap();
        assert_eq!((line.argv, line.extras.as_str()), (argv(&["claude", "--model", "fable", "--effort", "high"]), "--add-dir '~/x y' --verbose"));
        assert!(line.env.contains(&(ARGUMENTS.to_owned(), "--chrome --add-dir '~/x y' --verbose".to_owned())), "{:?}", line.env);
        let tilde = start(&["agent:codex", "--arguments", "--add-dir ~/x"]).unwrap().unwrap();
        assert_eq!(tilde.extras, "--add-dir ~/x");
        // A task, as a new workspace gives it: the agent's own first words.
        let task = start(&["agent:claude@work", "--model", "fable", "--effort", "high", "--first", "--fix the build"]).unwrap().unwrap();
        assert_eq!(task.argv, ["claude", "--model", "fable", "--effort", "high", "--", "--fix the build"]);
        assert_eq!(start(&["agent:agy", "--first", "hello"]).unwrap().unwrap().argv, ["agy", "--model", "pro-high", "--effort", "high", "--prompt-interactive=hello"]);
        // A chat's: before what it takes up and its first words, which stay words.
        let chat = start(&["chat:claude@work", "--model", "fable", "--arguments", "--add-dir /x", "--first", "--arguments"]).unwrap().unwrap();
        assert_eq!((chat.argv, chat.extras.as_str()), (argv(&["chat:claude", "--model", "fable", "--first", "--arguments"]), "--add-dir /x"));
        assert_eq!(start(&["chat:claude", "--arguments", "--verbose"]).unwrap().unwrap().extras, "--verbose");
        // What cannot be is refused, and why is said.
        for (words, why) in [
            (&["agent:claude@work", "--arguments", "--add-dir 'open"][..], "quote"),
            (&["agent:claude@work", "--arguments", "--resume abc"][..], "--resume"),
            (&["agent:claude@work", "--arguments", "fix it"][..], "options"),
            (&["agent:claude@work", "--arguments", "--verbose", "--", "--chrome"][..], "Give this start's arguments once"),
            (&["chat:codex", "--arguments", "--search"][..], "takes no arguments"),
            (&["agent:claude@work", "--arguments"][..], "followed by"),
            (&["agent:claude@work", "--", "--resume", "abc"][..], "--resume"),
            (&["agent:claude@work", "--", "fix it"][..], "options"),
            (&["agent:claude@work", "--chrome"][..], "takes --model"),
            (&["agent:claude@work", "--model"][..], "followed by"),
            (&["agent:nobody"][..], "is no agent"),
            (&["agent:claude@gone"][..], "no profile called"),
            (&["chat:codex", "--", "--search"][..], "takes no arguments"),
        ] {
            let refused = start(words).unwrap_err();
            assert!(refused.contains(why), "{words:?}: {refused}");
        }
        // An effort alone: the agent's own program takes it in its own word,
        // a chat is told one only with a model.
        let none = Profiles::parse("");
        assert_eq!(none.start(&argv(&["agent:claude", "--effort", "high"]), None, "").unwrap().unwrap().argv, ["claude", "--effort", "high"]);
        assert!(none.start(&argv(&["chat:claude", "--effort", "high"]), None, "").unwrap_err().contains("only with a model"));
        let effort = Profiles::parse("[claude]\neffort = high\n");
        assert_eq!(effort.start(&argv(&["chat:claude"]), None, "").unwrap().unwrap().argv, ["chat:claude"]);
        assert_eq!(effort.start(&argv(&["claude"]), None, "").unwrap().unwrap().argv, ["claude", "--effort", "high"]);
        // An agent's own profile, of which the file says nothing, keeps the
        // arguments its start was given as any other does; with none, the
        // agent is as it is installed.
        let again = none.start(&argv(&["/bin/sh", "-c", "…"]), Some(Through { profile: "claude", extras: "--add-dir /x" }), "").unwrap().unwrap();
        assert_eq!((again.id.as_str(), again.extras.as_str()), ("claude", "--add-dir /x"));
        assert!(again.env.contains(&(ARGUMENTS.to_owned(), "--add-dir /x".to_owned())), "{:?}", again.env);
        assert_eq!(none.start(&argv(&["/bin/sh"]), Some(Through::plain("claude")), ""), Ok(None));
        assert!(none.start(&argv(&["/bin/sh"]), Some(Through { profile: "claude@gone", extras: "--add-dir /x" }), "").is_err());
        // What stands in for a Terminal gets that Terminal's arguments again.
        let again = profiles.start(&argv(&["/bin/sh", "-c", "…"]), Some(Through { profile: "claude@work", extras: "--add-dir '/a b'" }), "").unwrap().unwrap();
        assert!(again.env.contains(&(ARGUMENTS.to_owned(), "--chrome --add-dir '/a b'".to_owned())), "{:?}", again.env);
        assert_eq!(again.extras, "--add-dir '/a b'");
    }

    #[test]
    fn what_runs_a_profile_is_told_a_line_each_with_the_model_it_starts_with() {
        let profiles = Profiles::parse("[claude@work]\nprogram = /opt/next/claude\nhome = /homes/work\nenvironment = NOTE=\"a b\" KEY=1\nmodel = fable\neffort = high\n");
        assert_eq!(profiles.runs("claude@work").unwrap(), "claude\n/opt/next/claude\nfable\nCLAUDE_CONFIG_DIR=/homes/work\nNOTE=a b\nKEY=1\n");
        // An agent's own, of which the file says nothing: as it is installed, if it is.
        let own = profiles.runs("codex").unwrap();
        let lines: Vec<&str> = own.lines().collect();
        assert!(lines.len() == 3 && lines[0] == "codex" && lines[2].is_empty() && (lines[1].is_empty() || lines[1].starts_with('/')), "{own}");
        assert_eq!(profiles.runs("claude@gone").unwrap_err(), "There is no profile called claude@gone on this computer.");
        assert!(profiles.runs("nobody").is_err());
    }

    #[test]
    fn words_put_into_one_line_split_into_the_same_words() {
        for words in [&["--add-dir", "/a b"][..], &["it's", "a \"b\" $c `d` \\e"], &["it's \"x\" \\ $y `z`"], &["", "~", "~/x", "--x=y,z"], &["ğüş çö", "a\tb"]] {
            let words = argv(words);
            assert_eq!(crate::settings::words(&join(&words)).as_deref(), Some(&words[..]), "{}", join(&words));
        }
        assert_eq!(join(&argv(&["--chrome", "--add-dir", "/shared"])), "--chrome --add-dir /shared");
    }

    #[test]
    fn a_conversation_taken_up_again_is_not_told_a_model_by_the_words_each_agent_takes_it_up_with() {
        let profiles = Profiles::parse("[claude]\nmodel = fable\n[codex]\nmodel = gpt-6\n[pi]\nmodel = small\n[opencode]\nmodel = big\n[agy]\nmodel = pro\n");
        let start = |words: &[&str]| profiles.start(&argv(words), None, "").unwrap().unwrap().argv;
        for words in [&["claude", "--continue"][..], &["claude", "-c"], &["claude", "--session-id", "abc"], &["claude", "--fork-session", "--resume=abc"], &["claude", "-p", "hi"],
            &["codex", "resume", "abc"], &["codex", "fork", "abc"], &["pi", "--session", "abc"], &["opencode", "-s", "abc"], &["agy", "--conversation", "abc"], &["chat:claude", "--resume", "abc"], &["claude", "-m", "opus"]] {
            assert_eq!(start(words), argv(words), "{words:?}");
        }
        // Codex's -c is a setting, and a word further on takes nothing up.
        assert_eq!(start(&["codex", "-c", "x=1"]), ["codex", "--model", "gpt-6", "-c", "x=1"]);
        assert_eq!(start(&["codex", "exec", "resume"]), ["codex", "--model", "gpt-6", "exec", "resume"]);
        assert_eq!(start(&["chat:codex", "--first", "resume"]), ["chat:codex", "--model", "gpt-6", "--first", "resume"]);
    }

    #[test]
    fn a_chat_takes_the_options_it_does_not_set_itself() {
        let words = |line: &str| crate::settings::words(line).unwrap();
        let kept = chat_words(Agent::Claude, &words("fix --chrome --model opus --add-dir /a /b -p --mcp-config=x.json --resume abc --settings '{\"a\": 1}' -- later"));
        assert_eq!(kept, ["--chrome", "--add-dir", "/a", "/b", "--mcp-config=x.json", "--settings", "{\"a\": 1}"]);
        // What it may do is its mode's to say.
        assert_eq!(chat_words(Agent::Claude, &words("--permission-mode=plan --dangerously-skip-permissions --chrome")), ["--chrome"]);
        for agent in [Agent::Codex, Agent::Antigravity, Agent::OpenCode] {
            assert_eq!(chat_words(agent, &words("--yolo -c a=b")), [""; 0], "{agent:?}");
        }
        // Pi's chat is its own program in RPC mode since 0.29: it keeps what
        // it does not set itself, as Claude Code's does.
        assert_eq!(chat_words(Agent::Pi, &words("--yolo -c a=b --extension x.ts --session s")), ["--yolo", "--extension", "x.ts"]);
    }

    #[test]
    fn every_agent_is_offered_as_it_is_and_then_as_it_was_set_up() {
        let profiles = Profiles::parse(FILE);
        let offered = profiles.offered(&[Agent::Claude, Agent::Codex, Agent::Antigravity]);
        assert_eq!(offered.iter().map(Profile::id).collect::<Vec<_>>(), ["claude", "claude@work", "codex", "codex@yolo", "agy"]);
        assert_eq!(offered[0].model, "fable");
        // Pi is not installed here: its profile waits.
        assert!(!offered.iter().any(|profile| profile.agent == Agent::Pi));
    }

    #[test]
    fn a_line_is_changed_where_it_stands_and_the_rest_is_left_as_written() {
        let text = with(FILE, "claude", "model", "opus").unwrap();
        assert_eq!(text, FILE.replace("model = fable", "model = opus"));
        // A new line comes under its profile's last, a new profile at the end.
        let text = with(FILE, "claude@work", "effort", "high").unwrap();
        assert!(text.contains("NOTE=\"two words\"\neffort = high\n\n[codex@yolo]"), "{text}");
        let text = with(FILE, "agy@fast", "arguments", "--mode auto").unwrap();
        assert!(text.ends_with("[pi@quick]\nmodel = small\n\n[agy@fast]\narguments = --mode auto\n"), "{text}");
        // An empty value takes the line away; one that was never there changes nothing.
        assert_eq!(with(FILE, "claude", "arguments", "").unwrap(), FILE.replace("arguments = --chrome\n", ""));
        assert_eq!(with(FILE, "claude", "effort", "").unwrap(), FILE);
        assert_eq!(with("", "codex", "arguments", "--search").unwrap(), "[codex]\narguments = --search\n");
        // What cannot be said is not written.
        assert!(with(FILE, "claude", "arguments", "'open").is_err());
        assert!(with(FILE, "pi", "home", "/x").is_err());
        assert!(with(FILE, "gpt", "model", "x").is_err());
        // A profile goes with its lines, and nothing else.
        assert_eq!(without(FILE, "claude@work"), FILE.replace("[claude@work]\nname = Work\nhome = /homes/work\nenvironment = HTTPS_PROXY=http://proxy:8080 NOTE=\"two words\"\n\n", ""));
        assert_eq!(without(FILE, "pi@quick"), FILE.replace("\n[pi@quick]\nmodel = small\n", ""));
        assert_eq!(without("[codex]\nmodel = x\n", "codex"), "");
        assert_eq!(Profiles::parse(&without(FILE, "claude")).list.len(), 3);
    }

    #[test]
    fn where_a_profile_has_its_agent_keep_its_own_is_its_home_or_what_its_variables_make_of_it() {
        let profiles = Profiles::parse(
            "[claude]\narguments = --chrome\n\n[claude@work]\nhome = /homes/work\n\n[claude@fast]\nhome = /homes/work\nmodel = haiku\n\n[claude@lab]\nenvironment = HOME=/lab\n\n\
             [claude@moved]\nhome = /homes/first\nenvironment = CLAUDE_CONFIG_DIR=/homes/last\n\n[claude@odd]\nenvironment = CLAUDE_CONFIG_DIR=relative\n\n\
             [codex@work]\nhome = /homes/codex\n\n[codex@lab]\nenvironment = HOME=/lab\n\n[pi@lab]\nenvironment = HOME=/lab\n\n\
             [pi@work]\nenvironment = PI_CODING_AGENT_DIR=/homes/pi\n\n[opencode@lab]\nenvironment = HOME=/lab\n",
        );
        assert!(profiles.problems.is_empty(), "{:?}", profiles.problems);
        let keeps = |id: &str| profiles.of(id).unwrap().keeps().map(|folder| folder.to_string_lossy().into_owned());
        assert_eq!(keeps("claude"), None);
        assert_eq!(keeps("claude@work").as_deref(), Some("/homes/work"));
        assert_eq!(keeps("claude@lab").as_deref(), Some("/lab/.claude"));
        // The last word, as in the Terminal.
        assert_eq!(keeps("claude@moved").as_deref(), Some("/homes/last"));
        assert_eq!(keeps("claude@odd"), None);
        assert_eq!(keeps("codex@lab").as_deref(), Some("/lab/.codex"));
        assert_eq!((keeps("pi@lab").as_deref(), keeps("pi@work").as_deref()), (Some("/lab/.pi/agent"), Some("/homes/pi")));
        // An agent in whose folder Moonship keeps nothing.
        assert_eq!(keeps("opencode@lab"), None);
        // Each folder once, with the first profile that keeps its agent there.
        let homes: Vec<(String, &str, String)> = profiles.homes().into_iter().map(|(id, agent, folder)| (id, agent.name(), folder.to_string_lossy().into_owned())).collect();
        let named = |id: &str, agent: &'static str, folder: &str| (id.to_owned(), agent, folder.to_owned());
        assert_eq!(homes, [
            named("claude@work", "claude", "/homes/work"),
            named("claude@lab", "claude", "/lab/.claude"),
            named("claude@moved", "claude", "/homes/last"),
            named("codex@work", "codex", "/homes/codex"),
            named("codex@lab", "codex", "/lab/.codex"),
            named("pi@lab", "pi", "/lab/.pi/agent"),
            named("pi@work", "pi", "/homes/pi"),
        ]);
        // A start through one says where, so that Moonship is set up there.
        let start = profiles.start(&argv(&["agent:claude@lab"]), None, "").unwrap().unwrap();
        assert_eq!((start.home, start.keeps), (None, Some(PathBuf::from("/lab/.claude"))));
    }

    /// A folder of its own for a test, gone with it.
    struct Lab(PathBuf);

    impl Lab {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("ms-profiles-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Lab(dir)
        }

        /// A file at `name` in it, which runs where `runs`.
        fn file(&self, name: &str, runs: bool) -> String {
            use std::os::unix::fs::PermissionsExt;
            let path = self.0.join(name);
            std::fs::write(&path, "#!/bin/sh\n").unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(if runs { 0o755 } else { 0o644 })).unwrap();
            path.display().to_string()
        }
    }

    impl Drop for Lab {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_program_on_a_disk_that_does_not_answer_is_refused_after_a_moment_and_holds_nobody() {
        use std::time::{Duration, Instant};
        let began = Instant::now();
        let away = looked("/away/claude", Duration::from_millis(20), || {
            std::thread::sleep(crate::patience::PATIENCE);
            true
        });
        assert_eq!(away, Err("/away/claude did not answer in time: is its disk there?".to_owned()));
        assert!(began.elapsed() < Duration::from_secs(30), "{:?}", began.elapsed());
        // One that answers is said as it is.
        assert_eq!(looked("/here/claude", crate::patience::PATIENCE, || true), Ok(()));
        assert_eq!(looked("/here/none", Duration::from_secs(5), || false), Err("nothing to run at /here/none".to_owned()));
    }

    #[test]
    fn a_program_that_is_not_there_is_refused_when_it_is_set_and_the_file_is_left_as_it_was() {
        let lab = Lab::new("program");
        let (runs, still) = (lab.file("claude-next", true), lab.file("notes", false));
        let text = "[claude@work]\nname = Work\n";
        assert_eq!(changed(text, "claude@work", "program", &runs).unwrap(), format!("[claude@work]\nname = Work\nprogram = {runs}\n"));
        let gone = format!("{}/gone", lab.0.display());
        for value in [gone.as_str(), still.as_str(), &lab.0.display().to_string()] {
            assert_eq!(changed(text, "claude@work", "program", value), Err(format!("nothing to run at {value}")));
        }
        // Emptied, it runs the one installed again; a file says what it likes.
        assert_eq!(changed(&format!("{text}program = {gone}\n"), "claude@work", "program", "").unwrap(), text);
        assert_eq!(Profiles::parse(&format!("{text}program = {gone}\n")).problems, []);
        assert!(changed(text, "claude@work", "program", "bin/claude").is_err_and(|why| why.contains("full path")));
    }

    #[test]
    fn a_variable_is_added_replaced_and_taken_away_alone_and_what_is_refused_is_said_in_the_same_words() {
        let text = "[claude@work]\nname = Work\nenvironment = NOTE=\"a b\" KEY=1 NOTE=c\n";
        let env = |text: &str| Profiles::parse(text).of("claude@work").unwrap().environment.clone();
        // Replaced where the first of its name stood; the other of that name goes.
        let replaced = changed(text, "claude@work", "variable", "NOTE=x y").unwrap();
        assert_eq!(env(&replaced), "'NOTE=x y' KEY=1");
        assert_eq!(Profiles::parse(&replaced).of("claude@work").unwrap().variables(), [("NOTE".to_owned(), "x y".to_owned()), ("KEY".to_owned(), "1".to_owned())]);
        // Added last; a value keeps its quotes and its dollar.
        let added = changed(&replaced, "claude@work", "variable", r#"TOKEN=it's $1"#).unwrap();
        assert_eq!(Profiles::parse(&added).of("claude@work").unwrap().variables().last().unwrap(), &("TOKEN".to_owned(), "it's $1".to_owned()));
        // Taken away by its name alone, and the line with the last.
        let taken = changed(&added, "claude@work", "variable", "NOTE").unwrap();
        assert_eq!(env(&taken), r#"KEY=1 "TOKEN=it's \$1""#);
        let none = changed(&changed(&taken, "claude@work", "variable", "KEY").unwrap(), "claude@work", "variable", "TOKEN").unwrap();
        assert_eq!(none, "[claude@work]\nname = Work\n");
        assert_eq!(changed(&none, "claude@work", "variable", "GONE").unwrap(), none);
        // To a profile the file says nothing of, and to the agent's own.
        assert_eq!(changed("", "claude", "variable", "KEY=1").unwrap(), "[claude]\nenvironment = KEY=1\n");
        // What the environment refuses, in its words, and nothing changes.
        for (variable, why) in [("TERM=dumb", "TERM is the Terminal's own"), ("TMUX=x", "TMUX is the Terminal's own"), ("MOONSHIP_X=1", "MOONSHIP_X is Moonship's own"), ("1A=x", "\"1A\" is not a name: a name is letters, digits and _, and does not begin with a digit"), ("open-key=sk-secret", "\"open-key\" is not a name: a name is letters, digits and _, and does not begin with a digit")] {
            assert_eq!(changed(text, "claude@work", "variable", variable), Err(why.to_owned()), "{variable}");
        }
        assert!(changed(text, "claude@work", "variable", "").is_err_and(|why| why.starts_with("variable is NAME=value")));
        assert!(changed(text, "claude@work", "variable", "=x").is_err());
    }

    #[test]
    fn a_name_looks_like_a_secrets_where_one_of_its_parts_is_a_word_keys_are_named_with() {
        // A part that has such a word in it, or is AUTH or PAT: more than
        // keys are hidden, and that is accepted.
        for secret in ["ANTHROPIC_API_KEY", "GITHUB_TOKEN", "token", "Db_Password", "MY_PASSWD", "PWD", "OPENAI_AUTH", "AWS_CREDENTIALS", "CREDENTIAL", "CLIENT_SECRET", "KEY", "NPM_AUTHTOKEN", "OPENAI_APIKEY", "GH_PAT", "KEYBOARD_LAYOUT", "MONKEY", "TOKENS", "SECRETARY", "PASSWORDS_FILE"] {
            assert!(looks_secret(secret), "{secret}");
        }
        for plain in ["HTTPS_PROXY", "AUTHOR", "PATH", "PATCH_LEVEL", "USED", "", "_"] {
            assert!(!looks_secret(plain), "{plain}");
        }
        // A value that begins as an issued key's is hidden whatever its name.
        for value in ["sk-ant-1", "ghp_x", "gho_x", "ghs_x", "github_pat_x", "glpat-x", "xoxb-1", "xoxp-1", "AKIAXX", "AIzaXX", "hf_x"] {
            assert!(hidden("SERVICE_URL", value), "{value}");
        }
        for value in ["http://proxy:3128", "sk", "skip-me", "akia", "", "1"] {
            assert!(!hidden("SERVICE_URL", value), "{value}");
        }
        // So is an address with a password in it, also one with a / in it.
        for value in ["postgresql://reader:word@db.example/data", "redis://:1234@cache.example", "https://me:a/b@a.example/x"] {
            assert!(hidden("DATABASE_URI", value), "{value}");
        }
        for value in ["postgresql://db.example/data", "ssh://git@a.example/me/it.git", "http://a.example:3128/@scope/it", "https://a.example/@scope/it", "me:word@a.example", "https://me:@a.example"] {
            assert!(!hidden("DATABASE_URI", value), "{value}");
        }
        // And one that has a key within it.
        for value in [r#"{"Authorization": "Bearer made-up", "Notion-Version": "2022-06-28"}"#, r#"{\"X-Api-Key\":\"1\"}"#, "https://a.example/mcp?all=1&token=2", "Cookie: me", "--header Proxy-Authorization=x", "as sk-ant-0123456789"] {
            assert!(hidden("OPENAPI_MCP_HEADERS", value), "{value}");
        }
        for value in [r#"{"Notion-Version":"2022-06-28","Authorization":""}"#, "https://a.example/mcp?token=&all=1", "/usr/bin:/opt/bin", "a task-sk-of-sixteen or sk-1", "über=1:ß=é", "= : ="] {
            assert!(!hidden("OPENAPI_MCP_HEADERS", value), "{value}");
        }
        let text = "[claude@work]\nname = Work\nenvironment = HTTPS_PROXY=x OPENAI_BASE=sk-1 GH_PAT=y\n";
        assert_eq!(values(text, "claude@work").unwrap(), r#"{"values":[{"name":"HTTPS_PROXY","value":"x"},{"name":"OPENAI_BASE","hidden":true},{"name":"GH_PAT","hidden":true}]}"#);
    }

    #[test]
    fn a_secret_line_of_a_test_build_never_starts_an_agent_without_its_variable() {
        let text = "[claude@work]\nname = Work\nenvironment = HTTPS_PROXY=x\nsecret = ANTHROPIC_API_KEY NOTE\n";
        let profiles = Profiles::parse(text);
        // Refused, its names said, and never started as another account.
        let refused = profiles.start(&["claude@work".to_owned()], None, "").unwrap_err();
        assert_eq!(refused, "Claude Code · Work did not start: ANTHROPIC_API_KEY and NOTE have no value on this computer, locked by a test build of Moonship. Give them again on the Agents page.");
        assert!(profiles.start(&["chat:claude@work".to_owned()], None, "").is_err());
        // Its names are told, with no value, and as such.
        let told = values(text, "claude@work").unwrap();
        assert!(told.contains(r#"{"name":"NOTE","value":"","unkept":true}"#) && !told.contains("keptIn"), "{told}");
        let listed = profiles.json(&[Agent::Claude], Can::ALL);
        assert!(listed.contains(r#""environment":["HTTPS_PROXY","ANTHROPIC_API_KEY","NOTE"]"#) && !listed.contains("profileSecrets") && !listed.contains(r#""secret""#), "{listed}");
        // Given again in plain text, each is no longer one without a value;
        // taken away, the same; the last leaves no `secret` line.
        let given = changed(text, "claude@work", "variable", "NOTE=hello").unwrap();
        assert_eq!(Profiles::parse(&given).of("claude@work").unwrap().unkept(), ["ANTHROPIC_API_KEY"]);
        let gone = changed(&given, "claude@work", "variable", "ANTHROPIC_API_KEY").unwrap();
        assert!(!gone.contains("secret"), "{gone}");
        assert!(Profiles::parse(&gone).start(&["claude@work".to_owned()], None, "").unwrap().is_some());
        // One like it is refused as it is, until each is given.
        let (id, both) = made(text, "claude", "Spare", &[("like", "claude@work"), ("variable", "NOTE=hello")]).unwrap();
        assert!(Profiles::parse(&both).start(&[id], None, "").unwrap_err().starts_with("Claude Code · Spare did not start: ANTHROPIC_API_KEY has no value on this computer, "));
        // And nobody writes such a line, or takes it away, by its word: it
        // is none a profile has.
        for (key, value) in [("secret", "NOTE"), ("secret", "NOTE=x"), ("secret", ""), ("lock", "HTTPS_PROXY"), ("unlock", "NOTE")] {
            let why = format!("a profile has name, program, home, arguments, environment, model, effort, fallback, hidden, colour, not {key:?}");
            assert_eq!(changed(text, "claude@work", key, value), Err(why.clone()), "{value}");
            assert_eq!(made(text, "claude", "Spare", &[(key, value)]), Err(format!("{key}: {why}")), "{value}");
        }
    }

    #[test]
    fn a_window_is_told_the_values_of_a_profiles_variables_and_a_keys_only_alone_and_the_list_names_them_alone_as_before() {
        let text = "[claude@work]\nname = Work\nhome = ~/w\nenvironment = HTTPS_PROXY=http://proxy:3128 ANTHROPIC_API_KEY=sk-1 'NOTE=a \"b\"' NOTE=c\n\n[codex]\nenvironment = CODEX_HOME=/c\n";
        // Each once, where it first stands, with the last value of its name;
        // the home's variable is not one of them; a key's is hidden.
        assert_eq!(values(text, "claude@work").unwrap(), r#"{"values":[{"name":"HTTPS_PROXY","value":"http://proxy:3128"},{"name":"ANTHROPIC_API_KEY","hidden":true},{"name":"NOTE","value":"c"}]}"#);
        assert_eq!(values(text, "codex").unwrap(), r#"{"values":[{"name":"CODEX_HOME","value":"/c"}]}"#);
        // A profile the file says nothing of has none; what is no profile, an answer of no.
        assert_eq!(values(text, "claude").unwrap(), r#"{"values":[]}"#);
        assert!(values(text, "claude@").is_err() && values(text, "nobody").is_err());
        // Asked alone, a key's too.
        assert_eq!(value(text, "claude@work", "ANTHROPIC_API_KEY").unwrap(), r#"{"name":"ANTHROPIC_API_KEY","value":"sk-1"}"#);
        assert_eq!(value(text, "claude@work", "NOTE").unwrap(), r#"{"name":"NOTE","value":"c"}"#);
        assert_eq!(value(text, "claude@work", "GONE"), Err("claude@work has no variable GONE".to_owned()));
        // What every client is told of profiles is as it was, byte for byte:
        // the names alone.
        let listed = Profiles::parse(text).json(&[Agent::Claude, Agent::Codex], Can::ALL);
        assert_eq!(
            listed,
            r#"{"profiles":[{"id":"claude","agent":"claude","title":"Claude Code","name":"","program":"","home":"","arguments":"","environment":[],"model":"","effort":"","signIn":"claude","usageOf":"claude"},{"id":"claude@work","agent":"claude","title":"Claude Code · Work","name":"Work","program":"","home":"~/w","arguments":"","environment":["HTTPS_PROXY","ANTHROPIC_API_KEY","NOTE","NOTE"],"model":"","effort":"","signIn":"claude@work","usageOf":"claude@work"},{"id":"codex","agent":"codex","title":"Codex","name":"","program":"","home":"","arguments":"","environment":["CODEX_HOME"],"model":"","effort":"","signIn":"codex","usageOf":"codex"}],"profileProblems":[],"agentVersions":true,"profileSetup":true,"profileCarry":true,"profileSignIn":true,"agentUpdates":true,"moonshipUpdates":true,"mcpServers":true}"#
        );
        assert!(!listed.contains("sk-1") && !listed.contains("proxy:3128"), "{listed}");
        // And where the Core is of before, what that one cannot.
        for (can, word) in [(Can { updates: false, ..Can::ALL }, "agentUpdates"), (Can { signs: false, ..Can::ALL }, "profileSignIn"), (Can { moonship: false, ..Can::ALL }, "moonshipUpdates")] {
            assert_eq!(Profiles::parse(text).json(&[Agent::Claude, Agent::Codex], can), listed.replace(&format!(r#""{word}":true"#), &format!(r#""{word}":false"#)));
        }
    }

    #[test]
    fn a_variable_is_called_anew_where_it_stands_with_its_value_and_a_name_that_is_none_or_taken_is_refused() {
        let text = "[claude@work]\nname = Work\nenvironment = A=1 'B=x y' A=2 C=3\n";
        let env = |text: &str| Profiles::parse(text).of("claude@work").unwrap().environment.clone();
        assert_eq!(env(&renamed(text, "claude@work", "B", "OPENAI_BASE_URL").unwrap()), "A=1 'OPENAI_BASE_URL=x y' A=2 C=3");
        assert_eq!(env(&renamed(text, "claude@work", "A", "D").unwrap()), "D=1 'B=x y' D=2 C=3");
        assert_eq!(renamed(text, "claude@work", "C", "C").unwrap(), text);
        for (new, why) in [("B", "B is set already: give it its value in its own row"), ("", "A variable needs a name, as HTTPS_PROXY."), ("MOONSHIP_HOME", "MOONSHIP_HOME is Moonship's own"), ("TERM", "TERM is the Terminal's own"), ("9LIVES", "\"9LIVES\" is not a name: a name is letters, digits and _, and does not begin with a digit"), ("MY VAR", "\"MY VAR\" is not a name: a name is letters, digits and _, and does not begin with a digit")] {
            assert_eq!(renamed(text, "claude@work", "C", new), Err(why.to_owned()), "{new}");
        }
        assert_eq!(renamed(text, "claude@work", "GONE", "X"), Err("claude@work has no variable GONE".to_owned()));
    }

    #[test]
    fn a_profile_signs_in_as_the_agent_in_a_folder_of_its_own_or_as_another_and_the_answer_says_whose() {
        let text = "[claude@work]\nname = Work\nhome = ~/w\n\n[claude@same]\nhome = ~/w/\n\n[claude@moved]\nenvironment = CLAUDE_CONFIG_DIR=/m\n\n[claude@plain]\nmodel = opus\n\n[codex@x]\nname = X\n";
        let whose = |text: &str| {
            use crate::json::{Kind, Value};
            let told = crate::json::parse(&Profiles::parse(text).json(&[Agent::Claude, Agent::Codex], Can::ALL)).unwrap();
            let Some(Value { kind: Kind::Array(all), .. }) = told.get("profiles") else { panic!("{text}") };
            let said = |profile: &Value, name: &str| profile.get(name).and_then(Value::as_str).unwrap().to_owned();
            all.iter().map(|profile| format!("{}>{}", said(profile, "id"), said(profile, "signIn"))).collect::<Vec<_>>().join(" ")
        };
        // The first of each folder, the agent's own first of the usual one,
        // also where the file says nothing of it.
        assert_eq!(whose(text), "claude>claude claude@work>claude@work claude@same>claude@work claude@moved>claude@moved claude@plain>claude codex>codex codex@x>codex");
        // Another's, said as that one says it; the agent's own, by no home.
        let set = |id: &str, who: &str| changed(text, id, "sign-in", who).map(|text| Profiles::parse(&text).of(id).unwrap().home.clone());
        assert_eq!(set("claude@plain", "claude@same").unwrap(), "~/w/");
        assert_eq!(set("claude@plain", "claude@moved").unwrap(), "/m");
        assert_eq!(set("claude@work", "claude").unwrap(), "");
        assert_eq!(set("claude@work", "").unwrap(), "");
        assert_eq!(whose(&changed(text, "claude@plain", "sign-in", "claude@work").unwrap()), "claude>claude claude@work>claude@work claude@same>claude@work claude@moved>claude@moved claude@plain>claude@work codex>codex codex@x>codex");
        // Its own: the one it has where no other has it, else one given.
        assert_eq!(set("claude@moved", "own").unwrap(), "");
        assert_eq!(set("claude@plain", "own").unwrap(), "~/.config/moonship/homes/claude-plain");
        assert_eq!(set("claude@same", "own").unwrap(), "~/.config/moonship/homes/claude-same");
        let taken = format!("{text}\n[claude@other]\nhome = ~/.config/moonship/homes/claude-plain\n\n[claude@third]\nhome = ~/.config/moonship/homes/claude-plain-2\n");
        assert_eq!(changed(&taken, "claude@plain", "sign-in", "own").map(|text| Profiles::parse(&text).of("claude@plain").unwrap().home.clone()).unwrap(), "~/.config/moonship/homes/claude-plain-3");

        // Never another agent's, nor one that is not there; and only Claude
        // Code and Codex have a folder of their own.
        assert_eq!(set("claude@work", "codex@x"), Err("codex@x is a profile of Codex, not of Claude Code".into()));
        assert_eq!(set("claude@work", "claude@nobody"), Err("There is no profile called claude@nobody on this computer.".into()));
        assert!(changed("", "agy@a", "sign-in", "own").is_err_and(|why| why.starts_with("a home of its own is for Claude Code and Codex")));
        assert!(changed("", "agy@a", "sign-in", "agy").is_ok_and(|text| text.trim().is_empty()));
    }

    #[test]
    fn a_profile_is_made_whole_at_once_or_not_at_all_and_a_refusal_begins_with_the_key_it_is_about() {
        let lab = Lab::new("made");
        let runs = lab.file("claude-nightly", true);
        let text = "[claude@nightly]\nname = Nightly\n";
        let (id, whole) = made(text, "claude", "Nightly", &[("program", &runs), ("sign-in", "own"), ("model", "opus"), ("effort", "high"), ("arguments", "--chrome"), ("environment", "A=1"), ("variable", "B=two words")]).unwrap();
        // Its id by the same file, and every line said under its heading.
        assert_eq!(id, "claude@nightly-2");
        assert_eq!(whole, format!("{text}\n[claude@nightly-2]\nname = Nightly\nprogram = {runs}\nhome = ~/.config/moonship/homes/claude-nightly-2\nmodel = opus\neffort = high\narguments = --chrome\nenvironment = A=1 'B=two words'\n"));
        // One value refused: nothing, and why, by its key first.
        let refused = |said: &[(&str, &str)]| made(text, "claude", "Work", said).unwrap_err();
        assert_eq!(refused(&[("model", "opus"), ("arguments", "--resume x")]), "arguments: --resume picks the conversation, which Moonship does: leave it out");
        assert_eq!(refused(&[("program", "/nowhere/claude")]), "program: nothing to run at /nowhere/claude");
        assert_eq!(refused(&[("program", "bin/claude")]), "program is a full path, or one from ~, not \"bin/claude\"");
        assert_eq!(refused(&[("variable", "TERM=x")]), "variable: TERM is the Terminal's own");
        assert_eq!(refused(&[("environment", "MOONSHIP_X=1")]), "environment: MOONSHIP_X is Moonship's own");
        assert_eq!(refused(&[("sign-in", "codex")]), "sign-in: codex is a profile of Codex, not of Claude Code");
        assert_eq!(refused(&[("speed", "fast")]), "speed: a profile has name, program, home, arguments, environment, model, effort, fallback, hidden, colour, not \"speed\"");
        assert_eq!(refused(&[("name", "Other")]), "name: it is said once, after the agent");
        assert_eq!(made(text, "claude", " ", &[]).unwrap_err(), "name: A profile needs a name, as Work.");
        assert!(made(text, "agy", "Key", &[("sign-in", "own")]).unwrap_err().starts_with("sign-in: a home of its own is for Claude Code and Codex"));
        assert!(made(text, "nobody", "X", &[]).unwrap_err().starts_with("nobody is no agent"));
    }

    #[test]
    fn a_profile_made_like_another_has_all_of_it_but_its_name_its_sign_in_and_the_values_of_its_variables_too() {
        let lab = Lab::new("like");
        let runs = lab.file("claude-next", true);
        let text = format!("[claude@work]\nname = Work\nprogram = {runs}\nhome = ~/w\narguments = --chrome\nenvironment = KEY=secret NOTE=x\nmodel = fable\neffort = high\n");
        let like = |said: &[(&str, &str)]| {
            let (id, text) = made(&text, "claude", "Work 2", said).unwrap();
            Profiles::parse(&text).of(&id).unwrap().clone()
        };
        let copy = like(&[("like", "claude@work")]);
        assert_eq!((copy.id().as_str(), copy.name.as_str(), copy.program.as_str(), copy.home.as_str(), copy.arguments.as_str()), ("claude@work-2", "Work 2", runs.as_str(), "~/w", "--chrome"));
        assert_eq!((copy.environment.as_str(), copy.model.as_str(), copy.effort.as_str()), ("KEY=secret NOTE=x", "fable", "high"));
        // It signs in as the one it is like, which the answer says.
        let (_, both) = made(&text, "claude", "Work 2", &[("like", "claude@work")]).unwrap();
        assert!(Profiles::parse(&both).json(&[Agent::Claude], Can::ALL).contains(r#""effort":"high","signIn":"claude@work","usageOf":"claude@work"}"#));
        // Unless the request says otherwise; what it says comes after.
        let own = like(&[("sign-in", "own"), ("like", "claude@work"), ("variable", "NOTE"), ("model", "opus"), ("program", "")]);
        assert_eq!((own.home.as_str(), own.environment.as_str(), own.model.as_str(), own.program.as_str(), own.effort.as_str()), ("~/.config/moonship/homes/claude-work-2", "KEY=secret", "opus", "", "high"));
        // Like the agent's own, of which the file says nothing.
        let plain = like(&[("like", "claude")]);
        assert!(plain.home.is_empty() && plain.environment.is_empty() && plain.model.is_empty());
        // Never another agent's, nor one that is not there.
        assert_eq!(made(&text, "codex", "X", &[("like", "claude@work")]).unwrap_err(), "like: claude@work is a profile of Claude Code, not of Codex");
        assert_eq!(made(&text, "claude", "X", &[("like", "claude@gone")]).unwrap_err(), "like: There is no profile called claude@gone on this computer.");
        // A program that has gone since is copied as it is, and one the
        // request says instead, or none, is what counts: only a program the
        // request says is refused where nothing runs.
        drop(lab);
        let (id, copied) = made(&text, "claude", "X", &[("like", "claude@work")]).unwrap();
        assert_eq!(Profiles::parse(&copied).of(&id).unwrap().program, runs);
        let (id, cleared) = made(&text, "claude", "X", &[("like", "claude@work"), ("program", "")]).unwrap();
        assert_eq!(Profiles::parse(&cleared).of(&id).unwrap().program, "");
        assert_eq!(made(&text, "claude", "X", &[("like", "claude@work"), ("program", &runs)]).unwrap_err(), format!("program: nothing to run at {runs}"));
    }

    #[test]
    fn what_goes_on_in_a_profiles_place_is_kept_in_its_file_and_told_at_the_end_of_it_only_where_said() {
        let text = "[claude@work]\nname = Work\nfallback = claude@personal\nhidden = yes\ncolour = green\n\n[claude@personal]\nname = Personal\n";
        let profiles = Profiles::parse(text);
        assert!(profiles.problems.is_empty(), "{:?}", profiles.problems);
        let work = profiles.of("claude@work").unwrap();
        assert_eq!((work.fallback.as_str(), work.is_hidden(), work.colour.as_str()), ("claude@personal", true, "green"));
        // None of it changes what a start runs.
        assert!(Profiles::parse("[claude]\nfallback = claude@work\ncolour = red\nhidden = yes\n").of("claude").unwrap().plain());
        // Told after all an earlier window reads, and only where said.
        let told = profiles.json(&[Agent::Claude], Can::ALL);
        assert!(told.contains(r#""signIn":"claude","usageOf":"claude","fallback":"claude@personal","hidden":true,"colour":"green"}"#), "{told}");
        assert!(told.contains(r#""name":"Personal","program":"","home":"","arguments":"","environment":[],"model":"","effort":"","signIn":"claude","usageOf":"claude"}"#), "{told}");
        // Set as other keys are, and what cannot be is refused.
        assert_eq!(changed(text, "claude@personal", "colour", "teal").unwrap(), format!("{text}colour = teal\n"));
        assert_eq!(changed(text, "claude@work", "hidden", "no").unwrap(), text.replace("hidden = yes\n", ""));
        assert_eq!(changed(text, "claude@work", "fallback", "claude@work").unwrap_err(), "fallback is another profile: a plan used up is not taken up again by itself");
        assert_eq!(changed(text, "claude@work", "fallback", "claude@gone").unwrap_err(), "There is no profile called claude@gone on this computer.");
        assert!(changed(text, "claude@work", "fallback", "codex").is_ok());
        assert_eq!(changed(text, "claude@work", "colour", "mauve").unwrap_err(), "colour is one of blue, orange, purple, teal, red, green, pink, yellow, not \"mauve\"");
        assert_eq!(changed(text, "claude@work", "hidden", "maybe").unwrap_err(), "hidden is yes or no, not \"maybe\"");
        let odd = Profiles::parse("[codex]\nfallback = work\n");
        assert_eq!(odd.problems, vec![(2, "fallback is a profile, as claude@personal, not \"work\"".to_owned())]);
        // A profile that goes takes with it every line that fell back on it.
        assert_eq!(unfallen(&without(text, "claude@personal"), "claude@personal"), "[claude@work]\nname = Work\nhidden = yes\ncolour = green\n");
        // A copy goes on in the same place, and is told apart and found.
        let (id, copied) = made(text, "claude", "Work 2", &[("like", "claude@work")]).unwrap();
        let copy = Profiles::parse(&copied).of(&id).unwrap().clone();
        assert_eq!((copy.fallback.as_str(), copy.is_hidden(), copy.colour.as_str()), ("claude@personal", false, ""));
    }

    #[test]
    fn a_name_gives_a_slug_that_none_has() {
        assert_eq!(slug_for("Work", &[]), "work");
        assert_eq!(slug_for("İş hesabı (yeni)", &[]), "is-hesabi-yeni");
        assert_eq!(slug_for("Work", &["work", "work-2"]), "work-3");
        assert_eq!(slug_for("!!!", &[]), "other");
        assert!(valid_slug(&slug_for("A very long name that goes on and on and on", &[])));
        for odd in ["", "Work", "-a", "a b", "a@b", &"a".repeat(33)] {
            assert!(!valid_slug(odd), "{odd:?}");
        }
    }
}

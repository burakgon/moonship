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

use crate::agents::{Agent, OFFERED};
use std::path::PathBuf;

/// What a profile may say, in the order the file is written in.
pub const KEYS: [&str; 7] = ["name", "program", "home", "arguments", "environment", "model", "effort"];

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
    /// What it starts with unless told otherwise.
    pub model: String,
    pub effort: String,
}

/// A line of the file not understood: its number, and why.
pub type Problem = (usize, String);

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Profiles {
    pub list: Vec<Profile>,
    pub problems: Vec<Problem>,
}

/// What a start through a profile runs. Its program and the words it adds
/// are put in where the agent itself is started, from what the Terminal is
/// told: the same on a first start, when it is resumed, and as a chat.
#[derive(Debug, PartialEq)]
pub struct Start {
    /// The profile's id, as the Terminal is to remember it.
    pub id: String,
    /// The words to run in place of those given.
    pub argv: Vec<String>,
    /// What its environment adds, the last word.
    pub env: Vec<(String, String)>,
    /// The home of its own, which is to be there.
    pub home: Option<PathBuf>,
}

/// What a Terminal was told of its profile: the program in place of the
/// one found, and the words added to its command.
#[derive(Debug, Default, PartialEq)]
pub struct Told {
    pub program: Option<PathBuf>,
    pub words: Vec<String>,
}

/// What this program's Terminal was told of its profile, where that is one
/// of `agent`'s.
pub fn told(agent: Agent) -> Told {
    let var = |name: &str| std::env::var(name).ok();
    if var(VARIABLE).and_then(|id| named(&id).map(|(agent, _)| agent)) != Some(agent) {
        return Told::default();
    }
    Told {
        program: var(PROGRAM).filter(|program| program.starts_with('/')).map(PathBuf::from),
        words: var(ARGUMENTS).and_then(|line| crate::settings::words(&line)).unwrap_or_default(),
    }
}

/// The program of `agent` for what runs here: its profile's, or else the
/// one found.
pub fn program(agent: Agent) -> Option<PathBuf> {
    told(agent).program.or_else(|| agent.program())
}

/// Of the words a profile adds, those a chat passes on. Claude Code takes
/// every option with what follows it but those the chat sets itself, and
/// no word before the first option, which would be a message. Codex's
/// chats share one server and Antigravity's speak another protocol: they
/// take none.
pub fn chat_words(agent: Agent, words: &[String]) -> Vec<String> {
    const OWN: [&str; 27] = [
        "-p", "--print", "--input-format", "--output-format", "--json-schema", "--verbose", "--include-partial-messages",
        "--replay-user-messages", "--permission-prompt-tool", "--permission-mode", "--thinking-display", "--resume", "-r",
        "--continue", "-c", "--session-id", "--fork-session", "--no-session-persistence", "--model", "--effort", "--from-pr",
        "--teleport", "--remote", "--help", "-h", "--version", "-v",
    ];
    let mut kept = Vec::new();
    let mut keep = false;
    for word in words.iter().take_while(|word| *word != "--").filter(|_| agent == Agent::Claude) {
        if word.starts_with('-') {
            keep = !OWN.contains(&word.split_once('=').map_or(word.as_str(), |(flag, _)| flag));
        }
        if keep {
            kept.push(word.clone());
        }
    }
    kept
}

impl Profile {
    fn new(agent: Agent, slug: &str) -> Profile {
        Profile { agent, slug: slug.into(), name: String::new(), program: String::new(), home: String::new(), arguments: String::new(), environment: String::new(), model: String::new(), effort: String::new() }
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
        [&self.program, &self.home, &self.arguments, &self.environment, &self.model, &self.effort].iter().all(|said| said.is_empty())
    }

    /// The program it runs in place of the one found.
    pub fn runs(&self) -> Option<PathBuf> {
        folder(&self.program)
    }

    /// The home folder of its own.
    pub fn lives(&self) -> Option<PathBuf> {
        folder(&self.home)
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
        let mut env = self.variables();
        let keep = env.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(",");
        env.push((VARIABLE.to_owned(), self.id()));
        env.extend(self.runs().map(|program| (PROGRAM.to_owned(), program.to_string_lossy().into_owned())));
        env.extend((!self.arguments.is_empty()).then(|| (ARGUMENTS.to_owned(), self.arguments.clone())));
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
            "model" => &mut self.model,
            _ => &mut self.effort,
        };
        value.clone_into(field);
        Ok(())
    }
}

/// The variable that gives an agent a home of its own, for those whose
/// login is known to follow it.
pub fn home_variable(agent: Agent) -> Option<&'static str> {
    match agent {
        Agent::Claude => Some("CLAUDE_CONFIG_DIR"),
        Agent::Codex => Some("CODEX_HOME"),
        Agent::OpenCode | Agent::Pi | Agent::Antigravity => None,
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
    if value.chars().any(char::is_control) {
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
            Some(words) => words.iter().try_for_each(|word| match word.split_once('=') {
                Some((name, _)) if name.starts_with("MOONSHIP_") => Err(format!("{name} is Moonship's own")),
                Some((name, _)) if crate::core::foreign(name) || ["TERM", "COLORTERM", "TERM_PROGRAM", "TERM_PROGRAM_VERSION"].contains(&name) => Err(format!("{name} is the Terminal's own")),
                Some((name, _)) if !name.is_empty() && !name.starts_with(|c: char| c.is_ascii_digit()) && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') => Ok(()),
                _ => Err(format!("environment is words as NAME=value, not {word:?}")),
            }),
        },
        "model" | "effort" if value.contains(char::is_whitespace) => Err(format!("{key} is one word")),
        _ if KEYS.contains(&key) => Ok(()),
        _ => Err(format!("a profile has {}, not {key:?}", KEYS.join(", "))),
    }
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
    }
}

/// The agent and the slug an id names: `claude`, `agy@fast`.
pub fn named(id: &str) -> Option<(Agent, &str)> {
    let (agent, slug) = id.split_once('@').unwrap_or((id, ""));
    let agent = OFFERED.into_iter().find(|a| a.name() == agent)?;
    (slug.is_empty() && !id.contains('@') || valid_slug(slug)).then_some((agent, slug))
}

impl Profiles {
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
            let problem = if let Some(id) = line.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
                began = true;
                at = None;
                match named(id.trim()) {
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
                match (line.split_once('='), at) {
                    // Under a heading that was not understood: told once, there.
                    (_, None) => continue,
                    (None, _) => format!("not a line of a profile: {line:?}; one is a name, =, and a value"),
                    (Some((key, value)), Some(at)) => match profiles.list[at].set(key.trim(), value.trim()) {
                        Ok(()) => continue,
                        Err(problem) => problem,
                    },
                }
            };
            profiles.problems.push((number + 1, problem));
        }
        profiles
    }

    fn find(&self, agent: Agent, slug: &str) -> Option<&Profile> {
        self.list.iter().find(|profile| profile.agent == agent && profile.slug == slug)
    }

    /// The profile an id names.
    pub fn of(&self, id: &str) -> Option<&Profile> {
        let (agent, slug) = named(id)?;
        self.find(agent, slug)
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

    /// The profile `agent` goes through where it is named alone: that of
    /// the Terminal that opens it where it is one of the same agent's, else
    /// its own where the file changes how it starts.
    pub fn alone(&self, agent: Agent, opener: &str) -> Option<&Profile> {
        let own = || self.find(agent, "").filter(|profile| !profile.plain());
        self.of(opener).filter(|profile| profile.agent == agent && !(profile.slug.is_empty() && profile.plain())).or_else(own)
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
    pub fn start(&self, argv: &[String], through: Option<&str>, opener: &str) -> Result<Option<Start>, String> {
        let started = |profile: &Profile, argv: Vec<String>| Start { id: profile.id(), argv, env: profile.environment(), home: profile.lives() };
        if let Some(id) = through {
            // One that is gone since leaves the agent as it is installed.
            return Ok(self.of(id).map(|profile| started(profile, argv.to_vec())));
        }
        let Some(first) = argv.first() else { return Ok(None) };
        let (chat, word) = first.strip_prefix("chat:").map_or((false, first.as_str()), |word| (true, word));
        let path = !chat && word.starts_with('/');
        let (name, slug) = if path { (word.rsplit('/').next().unwrap_or_default(), None) } else { word.split_once('@').map_or((word, None), |(name, slug)| (name, Some(slug))) };
        let Some(agent) = OFFERED.into_iter().find(|agent| agent.name() == name || chat && agent.chat_name() == name) else { return Ok(None) };
        let profile = match slug {
            Some(slug) => self.find(agent, slug).filter(|_| !slug.is_empty()).ok_or_else(|| format!("There is no profile called {word} on this computer."))?,
            None => match self.alone(agent, opener) {
                Some(profile) => profile,
                None => return Ok(None),
            },
        };
        // The agent by its own word, which the launcher finds, or by the
        // path it was checked at.
        let first = if path { first.clone() } else if chat { format!("chat:{}", agent.chat_name()) } else { agent.name().to_owned() };
        let rest = &argv[1..];
        Ok(Some(started(profile, std::iter::once(first).chain(profile.chosen(chat, rest)).chain(rest.iter().cloned()).collect())))
    }
}

impl Profile {
    /// The words that tell the agent the model and effort the profile
    /// starts with, where the start, whose other words are `rest`, names
    /// none: as a chat takes them, or the agent's own program.
    fn chosen(&self, chat: bool, rest: &[String]) -> Vec<String> {
        let says = |flags: &[&str]| rest.iter().any(|word| flags.iter().any(|flag| word == flag || word.strip_prefix(flag).is_some_and(|more| more.starts_with('='))));
        // A conversation taken up again has its own.
        if says(&["--model", "-m", "--resume", "-r", "--conversation", "--session"]) || rest.first().is_some_and(|word| word == "resume") {
            return Vec::new();
        }
        // Antigravity names each level of a model as a model of its own.
        let level = if self.agent == Agent::Antigravity && !self.model.is_empty() && !self.effort.is_empty() { format!("{}-{}", self.model, self.effort) } else { self.model.clone() };
        match (level.as_str(), self.effort.as_str(), chat) {
            ("", "", _) => Vec::new(),
            ("", effort, true) => vec!["--effort".into(), effort.into()],
            (model, "", true) => vec!["--model".into(), model.into()],
            (model, effort, true) => vec!["--model".into(), model.into(), "--effort".into(), effort.into()],
            // The agent's own word for an effort alone: what follows the model's.
            ("", effort, false) => crate::models::flags(self.agent.name(), "", effort).split_off(2),
            (model, effort, false) => crate::models::flags(self.agent.name(), model, effort),
        }
    }
}

/// `text` with `key` of the profile `id` saying `value`; an empty value
/// takes the line away. Every other line stays as the person wrote it.
pub fn with(text: &str, id: &str, key: &str, value: &str) -> Result<String, String> {
    let (agent, _) = named(id).ok_or_else(|| format!("not a profile: {id:?}"))?;
    check(agent, key, value)?;
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let heading = |line: &str| line.trim().strip_prefix('[').and_then(|rest| rest.strip_suffix(']')).map(|id| id.trim().to_owned());
    let line = format!("{key} = {value}");
    match lines.iter().position(|line| heading(line).as_deref() == Some(id)) {
        None if value.is_empty() => {}
        None => {
            if lines.last().is_some_and(|last| !last.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.extend([format!("[{id}]"), line]);
        }
        Some(at) => {
            let end = lines[at + 1..].iter().position(|line| heading(line).is_some()).map_or(lines.len(), |next| at + 1 + next);
            let says = |line: &String| line.split_once('=').is_some_and(|(name, _)| name.trim() == key) && !line.trim_start().starts_with('#');
            match (lines[at + 1..end].iter().position(says).map(|found| at + 1 + found), value.is_empty()) {
                (Some(found), true) => drop(lines.remove(found)),
                (Some(found), false) => lines[found] = line,
                (None, true) => {}
                // After the profile's last line that says something.
                (None, false) => {
                    let last = lines[at..end].iter().rposition(|line| !line.trim().is_empty()).map_or(at, |last| at + last);
                    lines.insert(last + 1, line);
                }
            }
        }
    }
    Ok(lines.join("\n") + "\n")
}

/// `text` without the profile `id` and its lines.
pub fn without(text: &str, id: &str) -> String {
    let heading = |line: &str| line.trim().strip_prefix('[').and_then(|rest| rest.strip_suffix(']')).map(|id| id.trim().to_owned());
    let mut kept = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if let Some(found) = heading(line) {
            inside = found == id;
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
pub const HEADER: &str = "# The agents as you set them up on this computer. A profile begins with its\n# heading, [claude] for the agent as it is installed or [claude@work] for\n# another; under it name = value lines: name, program, home, arguments,\n# environment, model, effort. `moonship profiles` tells what is wrong.\n";

/// Where the profiles are: beside the settings.
pub fn path() -> Option<PathBuf> {
    Some(crate::settings::path()?.with_file_name("profiles"))
}

/// What tells one state of the file from another, for who watches it.
pub fn stamp() -> Option<(std::time::SystemTime, u64)> {
    let file = std::fs::metadata(path()?).ok()?;
    Some((file.modified().ok()?, file.len()))
}

/// The file's text: empty where there is none.
pub fn text() -> String {
    path().and_then(|path| std::fs::read(path).ok()).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default()
}

/// The profiles of this computer.
pub fn read() -> Profiles {
    Profiles::parse(&text())
}

/// Puts `text` in the file's place, for its owner alone: a value may be a
/// key. A file that would say nothing goes.
pub fn write(text: &str) -> Result<(), String> {
    let path = path().ok_or("There is no home folder to keep the profiles in.")?;
    if text.trim().is_empty() {
        return if path.exists() { crate::hooks::write(&path, None, true) } else { Ok(()) };
    }
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    crate::hooks::write(&path, Some(text.to_owned()), true)
}

/// Changes one line of one profile in the file, which begins with a word on
/// what it is where Moonship makes it.
pub fn set(id: &str, key: &str, value: &str) -> Result<(), String> {
    let old = text();
    let new = with(&old, id, key, value)?;
    write(&if old.is_empty() && !new.trim().is_empty() { format!("{HEADER}\n{new}") } else { new })
}

/// Takes a profile out of the file.
pub fn remove(id: &str) -> Result<(), String> {
    let old = text();
    if Profiles::parse(&old).of(id).is_none() {
        return Err(format!("There is no profile called {id} on this computer."));
    }
    write(&without(&old, id))
}

/// The agents installed on this computer.
pub fn installed() -> Vec<Agent> {
    let names = crate::directory::available();
    OFFERED.into_iter().filter(|agent| names.iter().any(|name| name == agent.name())).collect()
}

impl Profiles {
    /// What a window or a phone is told of the profiles of `installed`: all
    /// but the values of their environments, which may be keys.
    pub fn json(&self, installed: &[Agent]) -> String {
        use crate::json::quoted;
        let profiles: Vec<String> = self.offered(installed).iter().map(|profile| {
            let names: Vec<String> = profile.variables().iter().skip(usize::from(profile.lives().is_some())).map(|(name, _)| quoted(name)).collect();
            format!(
                r#"{{"id":{},"agent":{},"title":{},"name":{},"program":{},"home":{},"arguments":{},"environment":[{}],"model":{},"effort":{}}}"#,
                quoted(&profile.id()), quoted(profile.agent.name()), quoted(&profile.title()), quoted(&profile.name), quoted(&profile.program), quoted(&profile.home),
                quoted(&profile.arguments), names.join(","), quoted(&profile.model), quoted(&profile.effort)
            )
        }).collect();
        let problems: Vec<String> = self.problems.iter().map(|(line, problem)| format!(r#"{{"line":{line},"problem":{}}}"#, quoted(problem))).collect();
        format!(r#"{{"profiles":[{}],"profileProblems":[{}]}}"#, profiles.join(","), problems.join(","))
    }
}

const USAGE: &str = "moonship profiles [--json]\nmoonship profiles add <agent> <name>\nmoonship profiles set <id> <key> [<value>]\nmoonship profiles remove <id>\n\nA profile is an agent as you set it up: claude, or claude@work for another.\nIts keys: name, program, home, arguments, environment, model, effort.";

/// Makes another profile of `agent`, called `name`, and tells its id.
pub fn add(agent: &str, name: &str) -> Result<String, String> {
    let agent = OFFERED.into_iter().find(|offered| offered.name() == agent).ok_or_else(|| format!("{agent} is no agent: one is {}.", OFFERED.map(Agent::name).join(", ")))?;
    let name = name.trim();
    if name.is_empty() {
        return Err("A profile needs a name, as Work.".into());
    }
    let profiles = read();
    let taken: Vec<&str> = profiles.list.iter().filter(|profile| profile.agent == agent).map(|profile| profile.slug.as_str()).collect();
    let id = format!("{}@{}", agent.name(), slug_for(name, &taken));
    set(&id, "name", name).map(|()| id)
}

/// What a window or a phone asks of this computer's profiles, in the words
/// of the command: none to be told them, or `add AGENT NAME`, `set ID KEY
/// [VALUE]`, `remove ID` to change one first. The profiles after it, as
/// JSON; of a profile added, its id as well.
pub fn asked(words: &[String]) -> Result<String, String> {
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let added = match words.as_slice() {
        [] => None,
        ["add", agent, name] => Some(add(agent, name)?),
        ["set", id, key] => set(id, key, "").map(|()| None)?,
        ["set", id, key, value] => set(id, key, value.trim()).map(|()| None)?,
        ["remove", id] => remove(id).map(|()| None)?,
        _ => return Err("This Moonship does not know that of profiles.".into()),
    };
    let told = read().json(&installed());
    Ok(match added {
        Some(id) => format!(r#"{{"added":{},{}"#, crate::json::quoted(&id), &told[1..]),
        None => told,
    })
}

/// The same asked of another computer, whose Core reads and writes its own
/// file: what it tells is JSON, of a profile added its id.
fn elsewhere(args: &[&str]) -> Result<bool, String> {
    use crate::wire::{Reply, Request};
    let words = match args {
        [] | ["--json"] => Vec::new(),
        ["add" | "set" | "remove", ..] => args.iter().map(|word| (*word).to_owned()).collect(),
        _ => return Err(USAGE.into()),
    };
    // An earlier Moonship ends the talk at a request it does not know.
    let answer = match crate::cli::ask_running(&Request::Profiles { words }) {
        Err(error) if matches!(error.kind(), std::io::ErrorKind::UnexpectedEof | std::io::ErrorKind::BrokenPipe | std::io::ErrorKind::ConnectionReset) => return Err(OLDER.into()),
        answer => answer.map_err(|e| e.to_string())?,
    };
    match answer {
        Some(Reply::Text { text }) => {
            let added = crate::json::parse(&text).and_then(|told| told.get("added").and_then(crate::json::Value::as_str).map(str::to_owned));
            match (args.first(), added) {
                (Some(&"add"), Some(id)) => println!("{id}"),
                (None | Some(&"--json"), _) => println!("{text}"),
                _ => {}
            }
            Ok(true)
        }
        Some(Reply::Failed { reason }) if reason == "malformed request" => Err(OLDER.into()),
        Some(Reply::Failed { reason }) => Err(reason),
        _ => Err("That computer did not answer.".into()),
    }
}

const OLDER: &str = "The Moonship on that computer is older and knows no profiles: update it.";

/// `moonship profiles`: tells the profiles of this computer as their file
/// says them, with each problem in it, or changes one. Whether all is well.
pub fn run(args: &[&str]) -> Result<bool, String> {
    if crate::bridge::selected().is_some() {
        return elsewhere(args);
    }
    let done = here(args);
    // A window that lists this computer's agents hears of it at once.
    if matches!(args.first(), Some(&("add" | "set" | "remove"))) && done.is_ok() {
        let _ = crate::cli::ask_running(&crate::wire::Request::Profiles { words: Vec::new() });
    }
    done
}

fn here(args: &[&str]) -> Result<bool, String> {
    match args {
        [] => {
            let path = path().ok_or("no profiles file: neither MOONSHIP_SETTINGS nor HOME is set")?;
            let profiles = read();
            println!("# {}{}", path.display(), if path.exists() { "" } else { " (there is none: every agent as it is installed)" });
            for profile in profiles.offered(&installed()) {
                println!("\n[{}]", profile.id());
                for key in KEYS {
                    let value = match key {
                        "name" => &profile.name,
                        "program" => &profile.program,
                        "home" => &profile.home,
                        "arguments" => &profile.arguments,
                        "environment" => &profile.environment,
                        "model" => &profile.model,
                        _ => &profile.effort,
                    };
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
            println!("{}", read().json(&installed()));
            Ok(true)
        }
        ["add", agent, name] => add(agent, name).map(|id| {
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
        // What was understood still counts.
        assert_eq!(odd.list.iter().map(Profile::id).collect::<Vec<_>>(), ["claude", "pi@a"]);
        assert!(odd.list[0].plain());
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
        assert!(OFFERED.into_iter().all(|agent| crate::agents::interactive(agent.name())));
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
        let work = profiles.start(&resumed, Some("claude@work"), "").unwrap().unwrap();
        assert_eq!((work.id.as_str(), &work.argv), ("claude@work", &resumed));
        assert!(work.env.contains(&("CLAUDE_CONFIG_DIR".to_owned(), "/homes/work".to_owned())));
        // The profile is gone since: the agent as it is installed.
        assert_eq!(profiles.start(&resumed, Some("claude@gone"), ""), Ok(None));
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
        assert_eq!(profiles.start(&resumed, Some("claude"), "").unwrap().unwrap().argv, resumed);
    }

    #[test]
    fn a_chat_takes_the_options_it_does_not_set_itself() {
        let words = |line: &str| crate::settings::words(line).unwrap();
        let kept = chat_words(Agent::Claude, &words("fix --chrome --model opus --add-dir /a /b -p --mcp-config=x.json --resume abc --settings '{\"a\": 1}' -- later"));
        assert_eq!(kept, ["--chrome", "--add-dir", "/a", "/b", "--mcp-config=x.json", "--settings", "{\"a\": 1}"]);
        assert_eq!(chat_words(Agent::Claude, &words("--permission-mode=plan --dangerously-skip-permissions")), ["--dangerously-skip-permissions"]);
        for agent in [Agent::Codex, Agent::Antigravity, Agent::Pi, Agent::OpenCode] {
            assert_eq!(chat_words(agent, &words("--yolo -c a=b")), [""; 0], "{agent:?}");
        }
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

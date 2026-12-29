//! A profile of one computer made on another: what of it goes along, and
//! what stays where it is. Its settings go. A variable that may be a key
//! goes only where the person says so of that one, and what is a place of
//! its own computer, a path or an address of that computer itself, never
//! does: the other has its own. Its login is no part of it (ADR 0070): the
//! agent's own program signs in on each computer by itself, and nothing
//! here reads, sends or keeps a login.

use super::access;
use crate::agents::Agent;
use crate::chat::js::J;

/// A variable of a profile, as its own computer tells it (`super::values`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variable {
    pub name: String,
    pub holds: Holds,
}

#[derive(Clone, PartialEq, Eq)]
pub enum Holds {
    Value(String),
    /// It may be a key: its value is not told with the others.
    Key,
    /// It has no value on its own computer either (`Profile::unkept`).
    Nothing,
}

/// Never the value: it may be more than its name lets on.
impl std::fmt::Debug for Holds {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Holds::Value(_) => "Value",
            Holds::Key => "Key",
            Holds::Nothing => "Nothing",
        })
    }
}

/// What the answer to `values ID` tells of a profile's variables.
pub fn variables(answer: &str) -> Option<Vec<Variable>> {
    let told = J::parse(answer)?;
    told.get("values")?;
    let each = told.arr("values").iter().filter_map(|one| {
        let name = one.str("name")?.to_owned();
        let holds = match (one.str("value"), one.flag("hidden"), one.flag("unkept")) {
            (_, _, true) => Holds::Nothing,
            (Some(value), false, _) => Holds::Value(value.to_owned()),
            _ => Holds::Key,
        };
        Some(Variable { name, holds })
    });
    Some(each.collect())
}

/// A profile as its own computer has it.
#[derive(Clone, Copy, Debug)]
pub struct Of<'a> {
    pub agent: Agent,
    pub program: &'a str,
    pub arguments: &'a str,
    pub model: &'a str,
    pub effort: &'a str,
    pub colour: &'a str,
    pub variables: &'a [Variable],
}

/// Why something of a profile stays where it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// It is a path, or names one.
    Path,
    /// It is an address of its own computer itself.
    Here,
    /// A key stands within it.
    Key,
    /// It has no value.
    Nothing,
}

/// What of a profile goes to another computer, and what does not.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Along {
    /// What the other computer is told, in the words of `profiles add`.
    pub says: Vec<(&'static str, String)>,
    /// The names of the variables that go with it.
    pub variables: Vec<String>,
    /// The names of those that may be keys: each stays unless the person
    /// says that it goes.
    pub keys: Vec<String>,
    /// The program it runs in place of the one installed, which stays.
    pub program: Option<String>,
    /// What else stays, by its name or as it is written, and why.
    pub stays: Vec<(String, Why)>,
}

/// The path of its own computer that `value` is, or that stands in it: in an
/// option with its value, a list of folders, a word of a list.
pub(crate) fn path_in(value: &str) -> Option<&str> {
    let path = |part: &&str| *part == "~" || part.starts_with("~/") || part.starts_with('/') || part.starts_with("file:");
    Some(value).filter(path).or_else(|| value.split(['=', ':', ',', ';', ' ', '"', '\'']).find(path).filter(|_| !value.contains("://")))
}

/// Whether `value` leads somewhere on its own computer alone.
fn leads(value: &str) -> Option<Why> {
    if path_in(value).is_some() {
        return Some(Why::Path);
    }
    let host = value.split_once("://").map(|(_, rest)| rest.rsplit_once('@').map_or(rest, |(_, rest)| rest)).unwrap_or(value);
    ["localhost", "127.", "0.0.0.0", "[::1]", "::1"].iter().any(|own| host.starts_with(own)).then_some(Why::Here)
}

/// Whether a word of `words`, a profile's arguments, says a key: one a
/// service issued, or what follows an option named as a key is.
fn says_a_key(words: &[String]) -> bool {
    let named = |word: &String| word.starts_with("--") && !word.contains('=') && super::looks_secret(&word.trim_start_matches('-').replace('-', "_"));
    words.iter().any(|word| super::hidden("", word)) || words.windows(2).any(|pair| named(&pair[0]) && !pair[1].starts_with('-'))
}

impl Along {
    pub fn of(profile: Of<'_>) -> Along {
        let mut along = Along::default();
        for (key, value) in [("colour", profile.colour), ("model", profile.model), ("effort", profile.effort)] {
            if !value.is_empty() {
                along.says.push((key, value.to_owned()));
            }
        }
        if !profile.arguments.is_empty() {
            let words = crate::settings::words(profile.arguments).unwrap_or_default();
            let stays = match words.iter().find_map(|word| leads(word)) {
                _ if says_a_key(&words) => Some(("Its arguments".to_owned(), Why::Key)),
                Some(why) => Some((access::written(profile.agent, profile.arguments, "").unwrap_or_else(|_| profile.arguments.to_owned()), why)),
                None => None,
            };
            // What it may do unasked goes along all the same.
            let access = access::said(profile.agent, &words).and_then(|access| access::written(profile.agent, "", access).ok());
            let goes = if stays.is_some() { access } else { Some(profile.arguments.to_owned()) };
            along.says.extend(goes.map(|arguments| ("arguments", arguments)));
            along.stays.extend(stays);
        }
        for variable in profile.variables {
            // Whose home it names is said by its sign-in.
            if super::home_variable(profile.agent) == Some(variable.name.as_str()) {
                continue;
            }
            match &variable.holds {
                Holds::Key => along.keys.push(variable.name.clone()),
                Holds::Nothing => along.stays.push((variable.name.clone(), Why::Nothing)),
                Holds::Value(value) => match leads(value) {
                    Some(why) => along.stays.push((variable.name.clone(), why)),
                    None => {
                        along.says.push(("variable", format!("{}={value}", variable.name)));
                        along.variables.push(variable.name.clone());
                    }
                },
            }
        }
        along.program = Some(profile.program.to_owned()).filter(|program| !program.is_empty());
        along
    }

    /// The words that make the profile on the other computer: `name` as it
    /// is to be called there, and `sign_in`, whose sign-in it has there,
    /// none for an agent that has no choice of one.
    pub fn words(&self, agent: Agent, name: &str, sign_in: Option<&str>) -> Vec<String> {
        let mut words = vec!["add".to_owned(), agent.name().to_owned(), name.to_owned()];
        let mut say = |key: &str, value: &str| words.extend([key.to_owned(), value.to_owned()]);
        if let Some(whose) = sign_in {
            say("sign-in", whose);
        }
        for (key, value) in &self.says {
            say(key, value);
        }
        words
    }

    /// What stays, as sentences of a card or of the command: `here` is the
    /// computer it stays on, `there` the other, as a sentence names them.
    pub fn stays_words(&self, agent: Agent, here: &str, there: &str) -> Vec<String> {
        let mut said = Vec::new();
        let of = |why: Why| self.stays.iter().filter(|(_, w)| *w == why).map(|(name, _)| name.clone()).collect::<Vec<_>>();
        let paths: Vec<String> = self.program.iter().cloned().chain(of(Why::Path)).collect();
        let (stay, they_are) = if paths.len() == 1 { ("stays", "it is a path") } else { ("stay", "they are paths") };
        if !paths.is_empty() {
            let runs = if self.program.is_some() { format!(" {} runs its own {}.", capital(there), agent.title()) } else { String::new() };
            said.push(format!("{} {stay}: {they_are} on {here}.{runs}", crate::versions::and(&paths)));
        }
        for (why, one, more) in [
            (Why::Here, format!("it leads to {here} itself"), format!("they lead to {here} itself")),
            (Why::Key, "there is a key in them".to_owned(), "there are keys in them".to_owned()),
            (Why::Nothing, format!("it has no value on {here}"), format!("they have no value on {here}")),
        ] {
            let names = of(why);
            // Its arguments are several words.
            let many = names.len() > 1 || why == Why::Key;
            match (names.is_empty(), many) {
                (true, _) => {}
                (false, false) => said.push(format!("{} stays: {one}.", names[0])),
                (false, true) => said.push(format!("{} stay: {}.", crate::versions::and(&names), if why == Why::Key { &one } else { &more })),
            }
        }
        said
    }
}

/// What a computer told of one of its profiles, as far as it matters here.
struct Told {
    id: String,
    agent: Agent,
    name: String,
    title: String,
    told: J,
}

/// The profiles in what a computer tells (`Profiles::json`).
fn told(answer: &str) -> Option<Vec<Told>> {
    let answer = J::parse(answer)?;
    answer.get("profiles")?;
    let each = answer.arr("profiles").iter().filter_map(|one| {
        let word = |key: &str| one.str(key).unwrap_or_default().to_owned();
        Some(Told { id: word("id"), agent: Agent::named(one.str("agent")?)?, name: word("name"), title: word("title"), told: one.clone() })
    });
    Some(each.collect())
}

/// `moonship profiles copy ID --to COMPUTER`: makes the profile there and
/// says what stayed here. It signs in nowhere, and what is there of its
/// name already is left as it is.
pub fn copy(id: &str, to: &str) -> Result<(), String> {
    use crate::wire::Request;
    if crate::bridge::selected().is_some() {
        return Err("Say this on the computer that has the profile: moonship profiles copy <id> --to <computer>.".into());
    }
    let here = if cfg!(target_os = "macos") { "this Mac" } else { "this computer" };
    // Where no Core runs, its file is read here, for a person only as well.
    let ask = |words: Vec<String>| match super::told_by_the_core(&Request::Profiles { words: words.clone() })? {
        Some(answer) => Ok(answer),
        None => {
            crate::who::told(Some(std::process::id())).refuse("copy a profile")?;
            super::asked(&words)
        }
    };
    let mine = told(&ask(Vec::new())?).unwrap_or_default();
    let profile = mine.iter().find(|profile| profile.id == id).ok_or_else(|| format!("There is no profile {id} on {here}. moonship profiles lists them."))?;
    let variables = variables(&ask(vec!["values".to_owned(), id.to_owned()])?).unwrap_or_default();
    crate::bridge::select(to, "profiles")?;
    let there = |words: Vec<String>| super::told_by_the_core(&Request::Profiles { words }).and_then(|answer| answer.ok_or_else(|| format!("{to} did not answer.")));
    let theirs = told(&there(Vec::new())?).unwrap_or_default();
    if let Some(other) = theirs.iter().find(|other| other.id == id || other.agent == profile.agent && !profile.name.is_empty() && other.name.to_lowercase() == profile.name.to_lowercase()) {
        return Err(format!("{} is on {to} already. Nothing was changed there.", other.title));
    }
    if !theirs.iter().any(|other| other.agent == profile.agent) {
        return Err(format!("{0} is not installed on {to}. Install it there first: moonship --on {to} agents install {1}", profile.agent.title(), profile.agent.name()));
    }
    let word = |key: &str| profile.told.str(key).unwrap_or_default();
    let along = Along::of(Of { agent: profile.agent, program: word("program"), arguments: word("arguments"), model: word("model"), effort: word("effort"), colour: word("colour"), variables: &variables });
    let has = |id: &str| theirs.iter().any(|other| other.id == id && !id.is_empty() && id != profile.id);
    let signs_in = super::home_variable(profile.agent).is_some();
    let whose = signs_in.then(|| Some(word("signIn")).filter(|whose| has(whose)).unwrap_or("own"));
    let mut words = along.words(profile.agent, &profile.name, whose);
    if has(word("fallback")) {
        words.extend(["fallback".to_owned(), word("fallback").to_owned()]);
    }
    let made = J::parse(&there(words)?).and_then(|told| told.str("added").map(str::to_owned)).unwrap_or_else(|| id.to_owned());
    println!("{made} is on {to} now.");
    for sentence in along.stays_words(profile.agent, here, to) {
        println!("{sentence}");
    }
    let keys = &along.keys;
    if !keys.is_empty() {
        let (stay, they, them) = if keys.len() == 1 { ("stays", "it may be a key", "it") } else { ("stay", "they may be keys", "them") };
        println!("{} {stay}: {they}. Give {them} there on the Agents page of Settings.", crate::versions::and(keys));
    }
    if signs_in && whose == Some("own") {
        println!("Sign in to it there once, on the Agents page of Settings: a login stays on the computer it was made on.");
    }
    Ok(())
}

/// `words` with a capital, but for the name of a computer, which stays as
/// it is written.
fn capital(words: &str) -> String {
    match words.strip_prefix("this ") {
        Some(rest) => format!("This {rest}"),
        None => words.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn variable(name: &str, value: &str) -> Variable {
        let holds = if super::super::hidden(name, value) { Holds::Key } else { Holds::Value(value.to_owned()) };
        Variable { name: name.to_owned(), holds }
    }

    fn work<'a>(arguments: &'a str, program: &'a str, variables: &'a [Variable]) -> Of<'a> {
        Of { agent: Agent::Claude, program, arguments, model: "opus", effort: "high", colour: "blue", variables }
    }

    #[test]
    fn a_profiles_settings_go_and_its_keys_and_paths_stay() {
        let variables = [
            variable("HTTPS_PROXY", "http://proxy.example.com:8080"),
            variable("ANTHROPIC_API_KEY", "sk-ant-api03-not-a-real-key"),
            variable("SSL_CERT_FILE", "/etc/ssl/work.pem"),
            variable("CLAUDE_CONFIG_DIR", "~/.claude-work"),
            variable("ANTHROPIC_BASE_URL", "http://127.0.0.1:4000"),
        ];
        let along = Along::of(work("--chrome --max-turns 30", "~/bin/claude", &variables));
        assert_eq!(along.words(Agent::Claude, "Work", Some("own")).join(" "), "add claude Work sign-in own colour blue model opus effort high arguments --chrome --max-turns 30 variable HTTPS_PROXY=http://proxy.example.com:8080");
        assert_eq!(along.keys, ["ANTHROPIC_API_KEY"]);
        assert_eq!(
            along.stays_words(Agent::Claude, "this Mac", "studio"),
            ["~/bin/claude and SSL_CERT_FILE stay: they are paths on this Mac. studio runs its own Claude Code.", "ANTHROPIC_BASE_URL stays: it leads to this Mac itself."]
        );
        // Nothing that is told or printed of it has the key's value, nor
        // that of any other variable but in the words sent.
        assert!(!format!("{:?}", along.keys).contains("sk-ant"));
        assert!(!format!("{variables:?}").contains("sk-ant") && !format!("{variables:?}").contains("proxy.example"));
    }

    /// As an account beside the agent's own often stands in the file: a home
    /// by itself, and the option and the variable by which its agent works
    /// without asking. Neither is a key or a path by its words, and a start
    /// there without them would ask.
    #[test]
    fn what_lets_an_agent_work_without_asking_goes_along() {
        let text = "[claude@side]\nname = Side\nhome = ~/.config/moonship/homes/claude-side\narguments = --dangerously-skip-permissions\nenvironment = CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS=1\n";
        let told = variables(&super::super::values(text, "claude@side").unwrap()).unwrap();
        let along = Along::of(Of { agent: Agent::Claude, program: "", arguments: "--dangerously-skip-permissions", model: "", effort: "", colour: "", variables: &told });
        assert_eq!(along.words(Agent::Claude, "Side", Some("own")).join(" "), "add claude Side sign-in own arguments --dangerously-skip-permissions variable CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS=1");
        assert_eq!(along.variables, ["CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS"]);
        assert_eq!((along.keys, along.stays, along.program), (vec![], vec![], None));
    }

    #[test]
    fn arguments_with_a_path_or_a_key_stay_whole() {
        for (arguments, says) in [
            ("--mcp-config ~/work/mcp.json", "--mcp-config ~/work/mcp.json stays: it is a path on this Mac."),
            ("--mcp-config=/work/mcp.json", "--mcp-config=/work/mcp.json stays: it is a path on this Mac."),
            ("--api-key abc", "Its arguments stay: there is a key in them."),
            ("--settings '{\"env\":{\"TOKEN\":\"abc\"}}'", "Its arguments stay: there is a key in them."),
        ] {
            let along = Along::of(work(arguments, "", &[]));
            assert_eq!(along.stays_words(Agent::Claude, "this Mac", "studio"), [says], "{arguments}");
            assert!(!along.says.iter().any(|(key, _)| *key == "arguments"), "{arguments}");
        }
        for arguments in ["--chrome", "--model-provider work", "--allowedTools 'Bash(git log:*)'", "--append-system-prompt 'Answer in Turkish'"] {
            let along = Along::of(work(arguments, "", &[]));
            assert!(along.stays.is_empty(), "{arguments}: {:?}", along.stays);
            assert!(along.says.contains(&("arguments", arguments.to_owned())), "{arguments}");
        }
    }

    #[test]
    fn what_a_computer_tells_of_the_variables_is_read_as_it_is_told() {
        let told = r#"{"values":[{"name":"HTTPS_PROXY","value":"http://p:1"},{"name":"API_KEY","hidden":true},{"name":"GONE","value":"","unkept":true}]}"#;
        let read = variables(told).unwrap();
        assert_eq!(read, [Variable { name: "HTTPS_PROXY".into(), holds: Holds::Value("http://p:1".into()) }, Variable { name: "API_KEY".into(), holds: Holds::Key }, Variable { name: "GONE".into(), holds: Holds::Nothing }]);
        let along = Along::of(work("", "", &read));
        assert_eq!(along.stays_words(Agent::Claude, "this Mac", "studio"), ["GONE stays: it has no value on this Mac."]);
    }
}

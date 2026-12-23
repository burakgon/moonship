//! What one conversation says to Codex of the environment of its commands.
//! They run in that of the server which every Codex of a person shares, and
//! so of whoever started it first, in whatever project that was. Another
//! project's variables are left out by their names; a value is said over the
//! server's own socket alone, never on a command line, which every program
//! on the computer reads.
use crate::chat::js::J;
use crate::projects::{ports, variables};
use crate::sys;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::process::Command;

/// The person's own settings for it, and what each of ours begins with.
const POLICY: &str = "shell_environment_policy";

#[derive(Debug, Default)]
pub struct Apart {
    /// What a program here has in its environment, and which of it Moonship
    /// gave it.
    mine: BTreeMap<String, OsString>,
    given: Vec<String>,
    /// Under which names the server has something of another project.
    others: BTreeSet<String>,
}

impl Apart {
    pub fn new(server: Option<sys::Pid>, mine: BTreeMap<String, OsString>, given: Vec<String>) -> Apart {
        let theirs = server.map(sys::variables).unwrap_or_default();
        let mut others = variables::of_others(&theirs, &mine);
        let ports = ports::told_in(|name| theirs.get(name).cloned());
        others.extend(ports.into_iter().filter(|name| mine.get(*name) != theirs.get(*name)).map(str::to_owned));
        Apart { mine, given, others }
    }

    /// Whether the server has something of another project. The list of what
    /// it was given is no variable of any: that alone holds nothing up.
    pub fn others(&self) -> bool {
        self.others.iter().any(|name| name != variables::GIVEN)
    }

    pub fn is_empty(&self) -> bool {
        self.others.is_empty() && !self.given.iter().any(|name| self.mine.contains_key(name))
    }

    /// The settings of a conversation that has what a program here has:
    /// what it was given, and its own in place of another project's. What
    /// the person says in their own `config` goes before ours.
    pub fn settings(&self, config: &J) -> J {
        self.said(config, self.mine.iter().filter_map(|(name, value)| Some((name.as_str(), value.to_str()?))).collect())
    }

    /// The same by names alone, never a value: what is another project's
    /// goes, and nothing is given in its place.
    pub fn names(&self, config: &J) -> J {
        self.said(config, BTreeMap::new())
    }

    /// The same names as words for the command line of Codex's own program,
    /// which every program on the computer reads.
    pub fn words(&self, config: &J) -> Vec<String> {
        self.names(config).members().iter().flat_map(|(key, value)| ["-c".to_owned(), format!("{key}={}", value.text())]).collect()
    }

    /// Each is said by its whole path: none beside it goes. `own` is what
    /// may be said with its value.
    fn said(&self, config: &J, own: BTreeMap<&str, &str>) -> J {
        let policy = config.get(POLICY).unwrap_or(&J::Null);
        let out: Vec<&str> = self.others.iter().map(String::as_str).filter(|name| !own.contains_key(name)).collect();
        // Codex looks at no case where it leaves a name out, and does that
        // before it sets what is set.
        let again = |name: &str| self.others.contains(name) || out.iter().any(|out| out.eq_ignore_ascii_case(name));
        let theirs = policy.get("set");
        let ours = own.iter().filter(|(name, _)| self.given.iter().any(|given| given == **name) || again(name)).filter(|(name, _)| theirs.is_none_or(|set| set.get(name).is_none()) && !kept_out(policy, name));
        let mut all = ours.fold(J::obj(), |all, (name, value)| all.with(&format!("{POLICY}.set.{name}"), *value));
        if out.is_empty() {
            return all;
        }
        // Codex has two ways to say it, and a conversation that used the
        // other would undo what the person says in theirs.
        if !filters(policy).is_empty() {
            return out.iter().fold(all, |all, name| all.with(&format!("{POLICY}.filters.{name}"), "exclude"));
        }
        let excluded = policy.arr("exclude").iter().cloned().chain(out.iter().map(|name| J::from(*name)));
        all.set(&format!("{POLICY}.exclude"), J::Arr(excluded.collect()));
        all
    }
}

/// Codex's `words` on what a conversation was told of its environment,
/// without a value of it: they are shown, and kept with the chat.
pub fn unsaid(settings: &J, words: &str) -> String {
    let values = settings.members().iter().filter(|(key, _)| key.starts_with("shell_environment_policy.set.")).filter_map(|(_, value)| value.as_str()).filter(|value| !value.is_empty());
    values.fold(words.to_owned(), |words, value| words.replace(value, "…").replace(&value.escape_debug().to_string(), "…"))
}

/// What `command` gives the program it starts.
pub fn environment(command: &Command) -> BTreeMap<String, OsString> {
    command.get_envs().filter_map(|(name, value)| Some((name.to_str()?.to_owned(), value?.to_owned()))).collect()
}

fn filters(policy: &J) -> &[(String, J)] {
    policy.get("filters").map_or(&[], J::members)
}

/// Whether the person's own `policy` keeps `name` from Codex's commands,
/// wherever it comes from.
fn kept_out(policy: &J, name: &str) -> bool {
    let core = variables::CORE.iter().any(|known| known.eq_ignore_ascii_case(name));
    let inherits = match policy.str("inherit") {
        Some("none") => false,
        Some("core") => core,
        _ => true,
    };
    let keys: &[&str] = if policy.get("ignore_default_excludes") == Some(&J::Bool(false)) { &["*KEY*", "*SECRET*", "*TOKEN*"] } else { &[] };
    let theirs = policy.arr("exclude").iter().filter_map(J::as_str).chain(filters(policy).iter().filter(|(_, does)| does.as_str() == Some("exclude")).map(|(pattern, _)| pattern.as_str()));
    !inherits || theirs.chain(keys.iter().copied()).any(|pattern| fits(pattern.to_ascii_uppercase().as_bytes(), name.to_ascii_uppercase().as_bytes()))
}

/// Whether `name` is as `pattern` says, in which `*` is anything and `?` one
/// character.
fn fits(pattern: &[u8], name: &[u8]) -> bool {
    // Where the last `*` was, and how much of the name it has taken.
    let (mut p, mut n, mut any) = (0, 0, None);
    while n < name.len() {
        match pattern.get(p) {
            Some(b'*') => {
                any = Some((p + 1, n));
                p += 1;
            }
            Some(c) if *c == b'?' || *c == name[n] => (p, n) = (p + 1, n + 1),
            _ => {
                let Some((after, taken)) = any else { return false };
                any = Some((after, taken + 1));
                (p, n) = (after, taken + 1);
            }
        }
    }
    pattern[p..].iter().all(|c| *c == b'*')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apart(mine: &[(&str, &str)], given: &[&str], others: &[&str]) -> Apart {
        Apart {
            mine: mine.iter().map(|(name, value)| ((*name).to_owned(), OsString::from(value))).collect(),
            given: given.iter().map(|name| (*name).to_owned()).collect(),
            others: others.iter().map(|name| (*name).to_owned()).collect(),
        }
    }

    #[test]
    fn a_conversation_has_its_own_in_place_of_another_projects_and_goes_without_the_rest() {
        let all = apart(&[("API_URL", "https://x.test"), ("EDITOR", "vi"), ("PORT", "21340")], &["API_URL", "PORT"], &[]);
        assert_eq!(all.settings(&J::Null).text(), r#"{"shell_environment_policy.set.API_URL":"https://x.test","shell_environment_policy.set.PORT":"21340"}"#);
        // None of its values is said where others read them.
        assert!(all.names(&J::Null).members().is_empty());
        let all = apart(&[("API_URL", "https://x.test"), ("NODE_ENV", "of-the-shell"), ("EDITOR", "vi")], &["API_URL"], &["API_URL", "NODE_ENV", "STRIPE_KEY"]);
        assert_eq!(all.settings(&J::Null).text(), r#"{"shell_environment_policy.set.API_URL":"https://x.test","shell_environment_policy.set.NODE_ENV":"of-the-shell","shell_environment_policy.exclude":["STRIPE_KEY"]}"#);
        assert_eq!(all.names(&J::Null).text(), r#"{"shell_environment_policy.exclude":["API_URL","NODE_ENV","STRIPE_KEY"]}"#);
    }

    #[test]
    fn what_differs_from_a_name_left_out_by_its_case_alone_stays() {
        let all = apart(&[("HTTP_PROXY", "http://mine"), ("PATH", "/bin")], &[], &["http_proxy", "path"]);
        assert_eq!(all.settings(&J::Null).text(), r#"{"shell_environment_policy.set.HTTP_PROXY":"http://mine","shell_environment_policy.set.PATH":"/bin","shell_environment_policy.exclude":["http_proxy","path"]}"#);
        // Their values stand on no command line, not even one that is no
        // secret: a login shell finds its own PATH.
        assert_eq!(all.names(&J::Null).text(), r#"{"shell_environment_policy.exclude":["http_proxy","path"]}"#);
    }

    #[test]
    fn what_the_person_says_to_codex_goes_before_what_a_conversation_says() {
        let all = apart(&[("API_URL", "https://x.test"), ("NPM_TOKEN", "x"), ("PORT", "21340")], &["API_URL", "NPM_TOKEN", "PORT"], &["STRIPE_KEY"]);
        let says = |policy: &str| all.settings(&J::obj().with(POLICY, J::parse(policy).unwrap())).text().replace("shell_environment_policy.", "");
        assert_eq!(says(r#"{"set":{"PORT":"3000","OTHER":"x"},"exclude":null}"#), r#"{"set.API_URL":"https://x.test","set.NPM_TOKEN":"x","exclude":["STRIPE_KEY"]}"#);
        // Theirs is said again, as ours stands in its place.
        assert_eq!(says(r#"{"exclude":["AWS_*","*token"]}"#), r#"{"set.API_URL":"https://x.test","set.PORT":"21340","exclude":["AWS_*","*token","STRIPE_KEY"]}"#);
        assert_eq!(says(r#"{"ignore_default_excludes":false}"#), r#"{"set.API_URL":"https://x.test","set.PORT":"21340","exclude":["STRIPE_KEY"]}"#);
        assert_eq!(says(r#"{"filters":{"API_*":"exclude","PORT":"include"}}"#), r#"{"set.NPM_TOKEN":"x","set.PORT":"21340","filters.STRIPE_KEY":"exclude"}"#);
        for inherit in ["core", "none"] {
            assert_eq!(says(&format!(r#"{{"inherit":"{inherit}"}}"#)), r#"{"exclude":["STRIPE_KEY"]}"#);
        }
    }

    #[test]
    fn the_words_for_a_command_line_are_names_and_never_a_value() {
        let secret = [("API_URL", "https://key@x.test"), ("STRIPE_KEY", "sk_live_of_mine"), ("PATH", "/bin")];
        let all = apart(&secret, &["API_URL", "STRIPE_KEY"], &["API_URL", "PATH", "STRIPE_KEY"]);
        let words = |policy: &str| all.words(&J::obj().with(POLICY, J::parse(policy).unwrap()));
        assert_eq!(words("{}"), ["-c", r#"shell_environment_policy.exclude=["API_URL","PATH","STRIPE_KEY"]"#]);
        assert_eq!(words(r#"{"exclude":["AWS_*"],"set":{"X":"sk_live_of_theirs"}}"#), ["-c", r#"shell_environment_policy.exclude=["AWS_*","API_URL","PATH","STRIPE_KEY"]"#]);
        assert_eq!(words(r#"{"filters":{"AWS_*":"exclude"}}"#), ["-c", r#"shell_environment_policy.filters.API_URL="exclude""#, "-c", r#"shell_environment_policy.filters.PATH="exclude""#, "-c", r#"shell_environment_policy.filters.STRIPE_KEY="exclude""#]);
        // The list of names that a server was given is no variable: what it
        // has of another project is what counts.
        assert!(!apart(&[], &[], &[variables::GIVEN]).others() && apart(&[], &[], &[variables::GIVEN, "X"]).others());
    }

    #[test]
    fn what_codex_says_of_a_conversations_environment_tells_none_of_its_values() {
        let said = apart(&[("API_KEY", r#"a "quoted" key"#), ("EMPTY", ""), ("PORT", "3000")], &["API_KEY", "EMPTY", "PORT"], &["STRIPE_KEY"]).settings(&J::Null);
        let words = r#"invalid type: string "a \"quoted\" key", expected a map in `API_KEY` (a "quoted" key), not 3000 as `PORT` nor STRIPE_KEY"#;
        assert_eq!(unsaid(&said, words), r#"invalid type: string "…", expected a map in `API_KEY` (…), not … as `PORT` nor STRIPE_KEY"#);
        assert_eq!(unsaid(&J::Null, "the model is not there"), "the model is not there");
    }

    #[test]
    fn a_pattern_is_read_as_codex_reads_it() {
        for (pattern, name) in [("*", ""), ("*", "A"), ("A*", "A"), ("*KEY*", "MY_KEY_2"), ("A?C", "ABC"), ("*_*_C", "A_B_X_C"), ("ABC", "ABC")] {
            assert!(fits(pattern.as_bytes(), name.as_bytes()), "{pattern} {name}");
        }
        for (pattern, name) in [("", "A"), ("A", ""), ("A?C", "AC"), ("*KEY", "KEYS"), ("A*B", "AC"), ("ABC", "ABCD")] {
            assert!(!fits(pattern.as_bytes(), name.as_bytes()), "{pattern} {name}");
        }
    }
}

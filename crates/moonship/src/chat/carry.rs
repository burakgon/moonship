//! A conversation goes on under another account of the same agent (0.52,
//! ADR-0083). A copy of the whole of it is made where that account's agent
//! keeps its own, under an id of its own, and that agent takes it up as one it
//! had all along: with what was thought, every step, what sub-agents said and
//! the files as they were. The conversation it is of is only read. Both are
//! there afterwards, each goes on for itself, and neither turns into the other.
//!
//! What lies where is each agent's own ([`claude`]); where one went on is kept
//! beside the chats of this computer ([`kept`]), and what was written there and
//! not sent goes along ([`along`]); the program of the conversation does the
//! work (`host::carrying`), as a person asked for it.

pub mod across;
pub mod along;
pub mod claude;
pub mod kept;
pub mod parcel;

use super::js::{self, J};
use crate::agents::Agent;
use crate::profiles::Profile;
use kept::Carried;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The agents whose conversations are copied whole, as chats name them. Any
/// other's go on from a brief of what was said.
pub const AGENTS: [&str; 1] = ["claude"];

/// How a conversation goes on where it is copied to: as it did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct As {
    pub model: String,
    pub effort: String,
    pub mode: String,
    /// What is said there at once, where the person wanted that.
    pub first: String,
}

impl As {
    /// Whether the Core may start an agent with these words: each is one of
    /// its kind, and none of them is taken for a flag or a command.
    pub fn told(&self) -> bool {
        let words = &self.first;
        let first = words.is_empty() || words.len() <= 200 && !words.starts_with(['-', '/', '!', '#']) && !words.chars().any(char::is_control) && !words.trim().is_empty();
        // A level may be told where no model is known: the other one's then.
        let model = if self.model.is_empty() { "any" } else { &self.model };
        first && crate::models::told(model, &self.effort) && (self.mode.is_empty() || crate::models::mode_told(&self.mode))
    }

    /// The same as words of Claude Code's own program, after its `--resume`.
    pub fn words(&self) -> Vec<String> {
        let flags = [("--model", &self.model), ("--effort", &self.effort), ("--permission-mode", &self.mode)];
        let chosen = flags.into_iter().filter(|(_, value)| !value.is_empty()).flat_map(|(flag, value)| [flag.to_owned(), value.clone()]);
        chosen.chain(Some(self.first.clone()).filter(|first| !first.is_empty())).collect()
    }

    /// The same of a chat, each beside the `--resume` that `id` is given by,
    /// in the order a chat's words are read in (`chat::program_of`): a level
    /// goes with a model there.
    pub fn chat_words(&self, id: &str) -> Vec<String> {
        let effort = if self.model.is_empty() { "" } else { self.effort.as_str() };
        let pairs = [("--model", self.model.as_str()), ("--effort", effort), ("--mode", &self.mode), ("--resume", id), ("--first", &self.first)];
        pairs.into_iter().filter(|(_, value)| !value.is_empty()).flat_map(|(flag, value)| [flag.to_owned(), value.to_owned()]).collect()
    }
}

/// What the state of a conversation says is chosen in it, and for what it does
/// not say or leaves to the account, what its record says of the last turn: the
/// other account may begin with others by itself.
pub fn as_it_is(state: &J, was: [Option<String>; 3]) -> As {
    let chosen = |id: &str| {
        let option = state.arr("options").iter().find(|option| option.str("id") == Some(id))?;
        option.str("value").filter(|value| !value.is_empty() && *value != "default").map(str::to_owned)
    };
    let [model, effort, mode] = was;
    // Asking before edits is a mode of its own, and the name of none chosen.
    let asks = state.arr("options").iter().any(|option| option.str("id") == Some("mode") && option.str("value") == Some("default"));
    As {
        model: chosen("model").or(model).unwrap_or_default(),
        effort: chosen("effort").or(effort).unwrap_or_default(),
        mode: chosen("mode").or_else(|| asks.then(|| "default".to_owned())).or(mode).unwrap_or_default(),
        first: String::new(),
    }
}

/// The profile `id` a conversation of `agent`, which is had through `own` where
/// that is known, may go on through; or why it may not.
pub fn profile(id: &str, agent: Agent, own: Option<&str>) -> Result<Profile, String> {
    let profile = crate::profiles::read().known(id).ok_or_else(|| format!("There is no profile called {id} on this computer."))?;
    if profile.agent != agent {
        return Err(format!("{} cannot take up a conversation with {}. It can go on from what was said: Continue with Another Agent.", profile.agent.title(), agent.title()));
    }
    if Some(id) == own {
        return Err(already(&profile));
    }
    profile.whole()?;
    Ok(profile)
}

/// Why nothing goes on through the profile it is had through.
pub fn already(profile: &Profile) -> String {
    format!("It goes on as {} already.", called(profile))
}

/// What an account is called beside its agent: by its name, and the one without
/// any by its agent's.
pub fn called(profile: &Profile) -> String {
    [&profile.name, &profile.slug].into_iter().find(|name| !name.is_empty()).cloned().unwrap_or_else(|| profile.agent.title().to_owned())
}

/// The folder the agent of `profile` keeps its conversations in: its own, or
/// the one all of this agent's have that are given none.
pub fn home(profile: &Profile) -> Option<PathBuf> {
    profile.keeps().or_else(|| usual(profile.agent))
}

/// Where `agent` keeps its own as it is started in a Terminal opened now, with
/// no profile. What this very program has from the profile it runs through is
/// no other's.
fn usual(agent: Agent) -> Option<PathBuf> {
    let given = std::env::var(crate::profiles::KEEP).unwrap_or_default();
    // None where the login shell does not answer: it may be any then.
    let shell = crate::agents::environment::answers().ok()?;
    usual_by(agent, &|name| {
        let said = shell.variable(name);
        said.filter(|said| !given.split(',').any(|one| one == name) || std::env::var_os(name).as_ref() != Some(said))
    })
}

fn usual_by(agent: Agent, variable: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let folder = |name: &str| variable(name).map(PathBuf::from).filter(|folder| folder.is_absolute());
    let (own, usual) = match agent {
        Agent::Claude => ("CLAUDE_CONFIG_DIR", ".claude"),
        _ => return None,
    };
    folder(own).or_else(|| Some(folder("HOME")?.join(usual)))
}

/// The record of the conversation `session` of `agent`, which its program keeps
/// in `home` where that is known: as it stands on this computer, in any of the
/// folders the agent keeps its own in here. One that went to another folder and
/// in which nothing was said since is still the one it was.
fn record_of(agent: Agent, session: &str, home: Option<&Path>) -> Option<PathBuf> {
    let homes = || home.map(Path::to_owned).into_iter().chain(usual(agent)).chain(crate::profiles::homes().into_iter().filter(|(_, of, _)| *of == agent).map(|(.., home)| home));
    let begun = |id: &str| homes().find_map(|home| super::drive::claude::kept_in(&home, id)).filter(|record| crate::claude::begun(record));
    begun(session).or_else(|| begun(&crate::conversations::moved::copied_from(agent.chat_name(), session)?))
}

/// A conversation that a person has go on under another account, as its own
/// program knows it.
pub struct Goes {
    pub agent: Agent,
    /// What its agent calls it, and the folder it works in.
    pub session: String,
    pub folder: String,
    /// The folder its program keeps its own in, where that is known.
    pub home: Option<PathBuf>,
    /// What its state says.
    pub state: J,
    /// It is a chat, and not in its agent's own program; and the Terminal it is
    /// in.
    pub chat: bool,
    pub terminal: u32,
    /// The profile it is had through, where that is known.
    pub own: Option<String>,
    /// The one it goes on through, and what is said there at once.
    pub to: Profile,
    pub first: String,
    /// What was written in it and not sent.
    pub along: along::Along,
}

impl Goes {
    /// Copies it, and has this computer's Core open the copy in a Terminal
    /// beside it: where it went, and that Terminal. `opens` is called between
    /// the two. Where any of it fails, nothing of it is left.
    pub fn go(&self, opens: impl FnOnce()) -> Result<(Carried, u32), String> {
        let name = self.agent.title();
        let record = record_of(self.agent, &self.session, self.home.as_deref()).ok_or_else(|| format!("{name} has nothing of this conversation on this computer’s disk yet. Send a message first."))?;
        let from = claude::Lies::of(&record).ok_or_else(|| format!("{name} keeps this conversation where Moonship cannot copy it."))?;
        let home = home(&self.to).ok_or_else(|| format!("Moonship cannot tell where {} keeps its conversations.", self.to.title()))?;
        let to = from.anew(home);
        let how = As { first: self.first.clone(), ..as_it_is(&self.state, super::drive::claude::as_it_was_in(&record)) };
        if !how.told() {
            return Err(crate::projects::UNKNOWN.into());
        }
        let made = claude::copy(&from, &to, None).map_err(|error| format!("The conversation could not be copied ({error}). Nothing was changed."))?;
        opens();
        let at = js::now_ms();
        let of = |profile: &Profile, session: &str| Carried { to: called(profile), of: "account".into(), profile: profile.id(), session: session.to_owned(), at, said: String::new() };
        let (here, there) = (of(&self.own_profile(&from.home), &self.session), of(&self.to, &to.id));
        let agent = self.agent.chat_name();
        // Its chat finds what goes along, and where it is from, as it opens.
        let opened = kept::comes(agent, &here, &there).and_then(|()| self.along.lay(agent, &to.id)).and_then(|()| self.opened(&to.id, &how));
        match opened {
            Ok(terminal) => {
                made.stays();
                // It is open: that this one says so only while its program
                // runs is no reason to take it away again.
                let _ = kept::note(agent, &here, &there);
                Ok((there, terminal))
            }
            Err(why) => {
                kept::forget(agent, &there);
                along::take_away(agent, &to.id);
                Err(why)
            }
        }
    }

    /// The profile it is had through: as its program told, else the one that
    /// keeps its own in `home`, else its agent as it is started plainly.
    fn own_profile(&self, home: &Path) -> Profile {
        let known = crate::profiles::read();
        let by_home = || known.homes().into_iter().find(|(_, agent, its)| *agent == self.agent && its == home).map(|(id, ..)| id);
        self.own.clone().or_else(by_home).and_then(|own| known.known(&own)).unwrap_or_else(|| Profile::plainly(self.agent))
    }

    fn opened(&self, id: &str, how: &As) -> Result<u32, String> {
        let (terminal, profile) = (self.terminal.to_string(), self.to.id());
        let form = if self.chat { "chat" } else { "terminal" };
        let words = ["carried", self.agent.chat_name(), id, &self.folder, form, &profile, &terminal, &how.model, &how.effort, &how.mode, &how.first];
        let told = crate::projects::turning::ask(&words).map_err(|why| if why == crate::projects::UNKNOWN { crate::who::OLDER.to_owned() } else { why })?;
        J::parse(&told).and_then(|told| told.num("terminal")).map(|terminal| terminal as u32).filter(|terminal| *terminal > 0).ok_or_else(|| crate::projects::CHECK.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn option(id: &str, value: &str) -> J {
        J::obj().with("id", id).with("value", value)
    }

    /// The other account's program may begin with another model, effort or mode
    /// by itself: what holds here is told to it, and what nobody chose is what
    /// the last turn had.
    #[test]
    fn it_goes_on_with_the_model_effort_and_permissions_it_had() {
        let was = || [Some("claude-opus-5-6".to_owned()), Some("high".to_owned()), Some("acceptEdits".to_owned())];
        let state = |options: Vec<J>| J::obj().with("options", J::Arr(options));
        let as_it_was = As { model: "claude-opus-5-6".into(), effort: "high".into(), mode: "acceptEdits".into(), first: String::new() };
        assert_eq!(as_it_is(&J::obj(), was()), as_it_was);
        assert_eq!(as_it_is(&state(vec![option("model", "default"), option("effort", ""), option("mode", "")]), was()), as_it_was);
        let chosen = as_it_is(&state(vec![option("model", "sonnet"), option("effort", "low"), option("mode", "plan")]), was());
        assert_eq!(chosen.words(), ["--model", "sonnet", "--effort", "low", "--permission-mode", "plan"]);
        // Asking before edits was chosen since that turn.
        assert_eq!(as_it_is(&state(vec![option("mode", "default")]), was()).mode, "default");
        assert_eq!(as_it_is(&J::obj(), [None, None, None]), As::default());
        assert_eq!(As::default().words(), Vec::<String>::new());
    }

    /// As a chat's own words are read: in their order, a level only with a
    /// model.
    #[test]
    fn a_chat_is_told_the_same_in_its_own_words() {
        const ID: &str = "306505f1-ed48-4685-bd9d-5cff75e4f1e3";
        let mut how = As { model: "sonnet".into(), effort: "low".into(), mode: "plan".into(), first: "continue".into() };
        let words = |how: &As| [vec!["chat:claude".to_owned()], how.chat_words(ID)].concat();
        assert_eq!(how.chat_words(ID), ["--model", "sonnet", "--effort", "low", "--mode", "plan", "--resume", ID, "--first", "continue"]);
        how.model.clear();
        assert_eq!(how.chat_words(ID), ["--mode", "plan", "--resume", ID, "--first", "continue"]);
        // Where Claude Code is not installed that is what is said of it.
        for how in [how, As::default()] {
            assert!(crate::chat::program_of("moonship", &words(&how)).unwrap().is_ok_and(|program| program[4..] == how.chat_words(ID)[..]) || !crate::chat::agents().contains(&"claude"));
        }
    }

    /// What the Core is told of it may come from anywhere: no flag and no
    /// command of an agent's is among it.
    #[test]
    fn no_word_of_it_is_a_flag_or_a_command() {
        let first = |first: &str| As { first: first.into(), ..As::default() }.told();
        assert!(first("") && first("continue"));
        for wrong in ["--dangerously-skip-permissions", "/logout", "!rm", "#memory", "a\nb", "  "] {
            assert!(!first(wrong), "{wrong}");
        }
        assert!(!As { model: "--add-dir".into(), ..As::default() }.told());
        assert!(!As { mode: "a b".into(), ..As::default() }.told());
        assert!(As { effort: "high".into(), ..As::default() }.told());
    }

    /// A program that runs through a profile has that one's folder in its
    /// environment, which is no other account's.
    #[test]
    fn an_account_without_a_folder_of_its_own_has_the_usual_one() {
        let usual = |config: Option<&str>| {
            let config = config.map(OsString::from);
            usual_by(Agent::Claude, &move |name| match name {
                "CLAUDE_CONFIG_DIR" => config.clone(),
                "HOME" => Some("/home/dev".into()),
                _ => None,
            })
        };
        assert_eq!(usual(None), Some("/home/dev/.claude".into()));
        assert_eq!(usual(Some("/home/dev/own")), Some("/home/dev/own".into()));
        assert_eq!(usual(Some("")), Some("/home/dev/.claude".into()));
    }
}

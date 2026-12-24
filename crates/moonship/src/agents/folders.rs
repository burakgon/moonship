//! The repositories of a project as an agent that starts in it has them. It
//! starts in one folder: its program is given the others in the way it takes
//! them, and our words tell it of all. Both are read from what the project
//! has each time an agent starts, and are kept nowhere else. Where the
//! project has one repository there is neither, and an agent starts as it
//! ever did.

use super::{Agent, acp};
use crate::projects::ports;
use crate::projects::repositories::Of;
use std::path::Path;
use std::process::Command;

/// Has Claude Code read the `CLAUDE.md` of the folders it is given as well.
const READS_THEIRS: &str = "CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD";

/// How our words of them begin.
const SEVERAL: &str = "This work has several Git repositories: ";

/// The way to the one the agent starts in, as our words have it.
const HERE: &str = "here";

#[derive(Clone, Debug, PartialEq, Eq)]
struct Folder {
    name: String,
    /// The way to it from where the agent starts.
    way: String,
    path: String,
    /// The agent doesn't have it by where it starts: it lies neither there
    /// nor below.
    other: bool,
}

/// The project's repositories that are there, the agent's own first; none
/// where that is the only one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Folders {
    all: Vec<Folder>,
    /// The first of the ten ports of the piece of work, where they are for
    /// its servers.
    port: Option<u16>,
}

impl Folders {
    /// Those of an agent that starts in `folder`, as its project has them now.
    pub fn of(folder: &Path) -> Folders {
        crate::chat::several::project(folder).map_or_else(Folders::default, |project| Folders::new(&project, folder))
    }

    /// Those of `project`, for an agent of this process's own in `folder`:
    /// it has the ports that this process was told, unless a person's own
    /// `PORT` goes before them.
    pub fn new(project: &Of, folder: &Path) -> Folders {
        let port = ports::told_in(|name| std::env::var_os(name)).contains(&"PORT").then(|| std::env::var("PORT").ok()?.parse().ok()).flatten();
        Folders::told(project, folder).at(port)
    }

    /// With the ports from `first` on, or none.
    pub fn at(mut self, first: Option<u16>) -> Folders {
        self.port = first;
        self
    }

    fn told(project: &Of, folder: &Path) -> Folders {
        let others = project.others(&folder.to_string_lossy());
        let mut all: Vec<Folder> = Vec::with_capacity(project.repositories.len());
        for one in &project.repositories {
            let other = others.iter().find(|(other, _)| other.folder == one.folder).map(|(_, way)| way.clone());
            let below = Path::new(&one.folder).strip_prefix(folder).ok().filter(|way| !way.as_os_str().is_empty());
            let way = other.clone().or_else(|| Some(format!("./{}", below?.display()))).unwrap_or_else(|| HERE.to_owned());
            all.push(Folder { name: one.name.clone(), way, path: one.folder.clone(), other: other.is_some() });
        }
        all.sort_by_key(|one| one.way != HERE);
        Folders { all, port: None }
    }

    /// Without those that `may` doesn't hold for.
    pub fn only(mut self, may: impl Fn(&Path) -> bool) -> Folders {
        self.all.retain(|one| may(Path::new(&one.path)));
        self
    }

    /// Whole paths of the folders its program is given beside its own.
    pub fn others(&self) -> impl Iterator<Item = &str> {
        self.all.iter().filter(|one| one.other).map(|one| one.path.as_str())
    }

    /// The folder of each.
    pub fn paths(&self) -> Vec<String> {
        self.all.iter().map(|one| one.path.clone()).collect()
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// Whether there is more than one.
    pub fn several(&self) -> bool {
        self.all.len() > 1
    }

    /// Our words of them, told once in a conversation: none where there is
    /// but one.
    pub fn words(&self) -> Option<String> {
        if !self.several() {
            return None;
        }
        let all: Vec<String> = self.all.iter().map(|one| format!("{} ({})", one.name, one.way)).collect();
        let ports = self.port.map_or_else(String::new, |first| format!(" It has ten ports of its own, {first} to {}: give each repository’s server one, in this order.", first + ports::TEN - 1));
        Some(format!(
            "{SEVERAL}{}. Each has its own branch and commits. Read a repository’s AGENTS.md or CLAUDE.md before you change it, and commit inside it.{ports}",
            all.join(", ")
        ))
    }

    /// The names of those, as a sentence has them: "server and docs".
    pub fn named(&self) -> Option<String> {
        let names: Vec<&str> = self.all.iter().filter(|one| one.other).map(|one| one.name.as_str()).collect();
        (!names.is_empty()).then(|| crate::chat::several::named(names))
    }

    /// Those that joined since there were the folders `had`.
    pub fn since(&self, had: &[String]) -> Folders {
        let all = self.all.iter().filter(|one| one.way != HERE && !had.contains(&one.path)).cloned().collect();
        Folders { all, port: None }
    }

    /// What a chat says of these, which joined the project, above the message
    /// from which on `agent` has them.
    pub fn joined(&self, agent: &str) -> Option<String> {
        let names: Vec<&str> = self.all.iter().map(|one| one.name.as_str()).collect();
        let (was, them) = if names.len() == 1 { ("was", "it") } else { ("were", "them") };
        (!names.is_empty()).then(|| format!("{} {was} added. {agent} has {them} from the next message on.", crate::chat::several::named(names)))
    }

    /// What a chat says of an agent that takes no folder but its own.
    pub fn told_only(&self, title: &str) -> Option<String> {
        let them = if self.others().count() == 1 { "is" } else { "are" };
        self.named().map(|names| format!("{title} was told where {names} {them}. It may ask before it changes files there."))
    }

    /// Has `command`, which is to run `agent`'s own program, start with them,
    /// where it takes them in words before all others; Codex's program does
    /// so only where a conversation begins (`codex::start::folders`).
    pub fn give(&self, agent: Agent, command: &mut Command) {
        match agent {
            Agent::Claude => {
                // One word each: a list after the option would end only at
                // the next one.
                command.args(self.others().map(|folder| format!("--add-dir={folder}")));
                self.reads_theirs(command);
            }
            Agent::Antigravity => {
                command.args(self.others().flat_map(|folder| ["--add-dir", folder]));
            }
            Agent::Pi => {
                command.args(self.words().iter().flat_map(|words| ["--append-system-prompt", words]));
            }
            Agent::Acp(at) => {
                command.args(taken(at, self.others()).flat_map(|(option, folder)| [option, folder]));
            }
            // OpenCode takes none: it works in any without asking, unless a
            // rule of its person's says otherwise.
            Agent::Codex | Agent::OpenCode => {}
        }
    }

    /// The same for one that slept: the folders it was given are among the
    /// words it had, and no other comes with it as it wakes.
    pub fn give_again(&self, agent: Agent, command: &mut Command) {
        match agent {
            Agent::Claude => self.reads_theirs(command),
            // What it was started with nobody can read.
            Agent::Pi => self.give(agent, command),
            _ => {}
        }
    }

    fn reads_theirs(&self, command: &mut Command) {
        let said = command.get_envs().any(|(name, value)| name == READS_THEIRS && value.is_some());
        if self.others().next().is_some() && !said {
            command.env(READS_THEIRS, "1");
        }
    }

    /// Whether `agent` works in all of them without being given more than its
    /// program is by [`Folders::give`]: of one that speaks ACP.
    pub fn given(&self, agent: Agent) -> bool {
        match agent {
            Agent::Acp(at) => taken(at, self.others()).count() == self.others().count(),
            Agent::OpenCode => true,
            _ => self.others().next().is_none(),
        }
    }

    /// Puts our words behind the task that `args` begin a conversation with,
    /// as a line of its own, for an agent that hears them in no other way:
    /// some name a conversation by its first words, which stay the person's.
    pub fn behind(&self, agent: Agent, args: &mut [String]) {
        let option = match agent {
            Agent::OpenCode => "--prompt=",
            Agent::Antigravity => "--prompt-interactive=",
            // The last word, after `--`.
            Agent::Acp(_) => "",
            // A hook of theirs tells the first two, a flag Pi.
            Agent::Claude | Agent::Codex | Agent::Pi => return,
        };
        let task = if option.is_empty() {
            args.len().checked_sub(1).filter(|at| *at > 0 && args[at - 1] == "--")
        } else {
            args.iter().position(|arg| arg.starts_with(option))
        };
        if let (Some(at), Some(words)) = (task, self.words())
            && !commands(&args[at][option.len()..])
        {
            args[at] = format!("{}\n\n{words}", args[at]);
        }
    }
}

/// Whether `agent`'s own program has the folders of its project as it starts
/// in a Terminal. Another has to be told there where they are.
pub fn takes(agent: Agent) -> bool {
    match agent {
        Agent::Claude | Agent::Codex | Agent::Pi | Agent::Antigravity => true,
        Agent::OpenCode => false,
        Agent::Acp(at) => acp::spoken(at).is_some_and(|spoken| spoken.folders.is_some()),
    }
}

/// Whether `words` are ours of a project's repositories, which an agent is
/// given each time it starts.
pub fn ours(words: &str) -> bool {
    words.starts_with(SEVERAL)
}

/// Whether `message` is a command of the agent's own, as `/init`, which
/// takes all that comes with it for its own.
pub fn commands(message: &str) -> bool {
    message.trim_start().starts_with('/')
}

/// Those of `folders` that the agent of entry `at` takes, each after the
/// option it takes it by.
fn taken<'a>(at: u8, folders: impl Iterator<Item = &'a str>) -> impl Iterator<Item = (&'static str, &'a str)> {
    let (option, most) = acp::spoken(at).and_then(|spoken| spoken.folders).unwrap_or(("", 0));
    // A comma parts two folders there.
    folders.filter(|folder| !folder.contains(',')).take(most).map(move |folder| (option, folder))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::chat::several::tests::{place, project};

    /// Of a project with these repositories, for an agent in `folder`.
    pub(crate) fn folders(folder: &str, all: &[&str]) -> Folders {
        let places: Vec<_> = all.iter().map(|path| place(path, path.rsplit('/').next().unwrap(), Path::new(path))).collect();
        project(&places).map_or_else(Folders::default, |project| Folders::told(&project, Path::new(folder)))
    }

    fn args(command: &Command) -> Vec<String> {
        command.get_args().map(|arg| arg.to_str().unwrap().to_owned()).collect()
    }

    /// What `agent`'s program is started with, for an agent in `/dev/web`.
    fn given(folders: &Folders, agent: Agent) -> (Vec<String>, bool) {
        let mut command = Command::new("agent");
        command.env_clear();
        folders.give(agent, &mut command);
        (args(&command), command.get_envs().any(|(name, value)| name == READS_THEIRS && value == Some("1".as_ref())))
    }

    #[test]
    fn our_words_name_every_repository_with_the_way_to_it_from_where_the_agent_starts() {
        let words = |folder: &str, all: &[&str]| folders(folder, all).words();
        assert_eq!(
            words("/dev/web", &["/dev/web", "/dev/server"]).unwrap(),
            "This work has several Git repositories: web (here), server (../server). Each has its own branch and commits. Read a repository’s AGENTS.md or CLAUDE.md before you change it, and commit inside it."
        );
        let named = |folder: &str, all: &[&str]| words(folder, all).unwrap().split_once(": ").unwrap().1.split_once(". Each").unwrap().0.to_owned();
        // From a folder in one of them, and from the second.
        assert_eq!(named("/dev/web/src", &["/dev/web", "/dev/server"]), "web (here), server (../../server)");
        assert_eq!(named("/dev/server", &["/dev/web", "/dev/server"]), "server (here), web (../web)");
        // Above them all, and in one that has another inside.
        assert_eq!(named("/dev/acme", &["/dev/acme/web", "/dev/acme/api"]), "web (./web), api (./api)");
        assert_eq!(named("/dev/acme", &["/dev/acme", "/dev/acme/vendor/server"]), "acme (here), server (./vendor/server)");
        assert_eq!(words("/dev/web", &[]), None);
        assert_eq!(words("/dev/acme", &["/dev/acme/web"]), None, "there are not several");
        // A piece of work with ports of its own has them for all its servers.
        let two = folders("/dev/web", &["/dev/web", "/dev/server"]);
        let ports = " It has ten ports of its own, 20010 to 20019: give each repository’s server one, in this order.";
        assert_eq!(two.clone().at(Some(20_010)).words().unwrap(), two.words().unwrap() + ports);
        assert_eq!(folders("/dev/web", &["/dev/web"]).at(Some(20_010)).words(), None);
    }

    #[test]
    fn only_folders_neither_here_nor_below_are_given_to_an_agent() {
        let others = |folder: &str, all: &[&str]| folders(folder, all).others().map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(others("/dev/web", &["/dev/web", "/dev/server", "/srv/docs"]), ["/dev/server", "/srv/docs"]);
        assert!(others("/dev/acme", &["/dev/acme/web", "/dev/acme/api"]).is_empty());
        assert_eq!(others("/dev/acme", &["/dev/acme", "/dev/acme/vendor", "/dev/api"]), ["/dev/api"]);
        // The one around it is another: from inside, it is not at hand.
        assert_eq!(others("/dev/acme/vendor", &["/dev/acme", "/dev/acme/vendor"]), ["/dev/acme"]);
    }

    #[test]
    fn each_agents_program_is_given_the_folders_as_it_takes_them() {
        let all = folders("/dev/web", &["/dev/web", "/dev/server", "/srv/docs"]);
        let words = all.words().unwrap();
        assert_eq!(given(&all, Agent::Claude), (vec!["--add-dir=/dev/server".into(), "--add-dir=/srv/docs".into()], true));
        assert_eq!(given(&all, Agent::Antigravity), (["--add-dir", "/dev/server", "--add-dir", "/srv/docs"].map(str::to_owned).to_vec(), false));
        assert_eq!(given(&all, Agent::Pi), (vec!["--append-system-prompt".into(), words], false));
        for name in ["gemini", "qwen"] {
            let expected = ["--include-directories", "/dev/server", "--include-directories", "/srv/docs"].map(str::to_owned).to_vec();
            assert_eq!(given(&all, Agent::offered(name).unwrap()), (expected, false), "{name}");
        }
        for name in ["codex", "opencode", "auggie", "kimi", "cline", "droid"] {
            assert_eq!(given(&all, Agent::offered(name).unwrap()), (vec![], false), "{name}");
        }
        // Who is given none as it starts there says so. Codex's program has
        // them another way.
        for agent in super::super::OFFERED {
            assert_eq!(takes(agent), agent == Agent::Codex || !given(&all, agent).0.is_empty(), "{agent:?}");
        }
        // Above them all, they are below it: nothing is given, but said.
        let above = folders("/dev/acme", &["/dev/acme/web", "/dev/acme/api"]);
        for agent in super::super::OFFERED {
            let expected = if agent == Agent::Pi { vec!["--append-system-prompt".to_owned(), above.words().unwrap()] } else { vec![] };
            assert_eq!(given(&above, agent), (expected, false), "{agent:?}");
        }
    }

    /// As it fell asleep it had them on its line, and wakes with those.
    #[test]
    fn one_that_wakes_is_given_no_folder_by_the_project() {
        let all = folders("/dev/web", &["/dev/web", "/dev/server"]);
        for agent in super::super::OFFERED {
            let mut command = Command::new("agent");
            command.env_clear();
            all.give_again(agent, &mut command);
            let words = if agent == Agent::Pi { vec!["--append-system-prompt".to_owned(), all.words().unwrap()] } else { vec![] };
            assert_eq!((args(&command), command.get_envs().count()), (words, usize::from(agent == Agent::Claude)), "{agent:?}");
        }
    }

    #[test]
    fn in_a_project_with_one_repository_no_agent_is_given_or_told_anything() {
        let one = folders("/dev/web", &["/dev/web"]);
        for folders in [&one, &Folders::default()] {
            for agent in super::super::OFFERED {
                assert_eq!(given(folders, agent), (vec![], false), "{agent:?}");
                let task: Vec<String> = ["--prompt=Fix it", "--prompt-interactive=Fix it", "--", "Fix it"].map(str::to_owned).to_vec();
                let mut args = task.clone();
                folders.behind(agent, &mut args);
                assert_eq!(args, task, "{agent:?}");
            }
            assert_eq!((folders.words(), folders.told_only("Kimi"), folders.others().next()), (None, None, None));
        }
    }

    #[test]
    fn a_persons_own_word_on_the_second_instructions_stays() {
        let mut command = Command::new("claude");
        command.env_clear().env(READS_THEIRS, "0");
        folders("/dev/web", &["/dev/web", "/dev/server"]).give(Agent::Claude, &mut command);
        assert_eq!(command.get_envs().map(|(_, value)| value.unwrap().to_str().unwrap()).collect::<Vec<_>>(), ["0"]);
    }

    #[test]
    fn an_agent_that_takes_only_some_folders_is_given_those() {
        let paths: Vec<String> = ["/dev/web".to_owned(), "/dev/a,b".to_owned()].into_iter().chain((1..=6).map(|n| format!("/dev/r{n}"))).collect();
        let all = folders("/dev/web", &paths.iter().map(String::as_str).collect::<Vec<_>>());
        let (gemini, qwen) = (Agent::offered("gemini").unwrap(), Agent::offered("qwen").unwrap());
        assert_eq!(given(&all, gemini).0.iter().filter(|arg| arg.starts_with('/')).count(), 5);
        assert_eq!(given(&all, qwen).0.iter().filter(|arg| arg.starts_with('/')).count(), 6);
        assert!(!all.given(gemini) && !all.given(qwen));
        let few = folders("/dev/web", &["/dev/web", "/dev/server"]);
        assert!(few.given(gemini) && few.given(qwen) && !few.given(Agent::offered("kimi").unwrap()));
    }

    #[test]
    fn our_words_stand_behind_a_task_for_an_agent_that_hears_them_in_no_other_way() {
        let all = folders("/dev/web", &["/dev/web", "/dev/server"]);
        let behind = |agent: &str, args: &[&str]| {
            let mut args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
            all.behind(Agent::offered(agent).unwrap(), &mut args);
            args
        };
        let task = format!("Fix it\n\n{}", all.words().unwrap());
        assert_eq!(behind("opencode", &["--model", "x", "--prompt=Fix it"]), ["--model".to_owned(), "x".into(), format!("--prompt={task}")]);
        assert_eq!(behind("agy", &["--prompt-interactive=Fix it"]), [format!("--prompt-interactive={task}")]);
        assert_eq!(behind("kimi", &["--", "Fix it"]), ["--".to_owned(), task]);
        // One that goes on says nothing new, and these hear it otherwise.
        assert_eq!(behind("agy", &["--conversation", "x"]), ["--conversation", "x"]);
        assert_eq!(behind("opencode", &["--prompt=/init"]), ["--prompt=/init"]);
        assert_eq!(behind("kimi", &["Fix it"]), ["Fix it"]);
        for agent in ["claude", "codex", "pi"] {
            assert_eq!(behind(agent, &["--", "Fix it"]), ["--", "Fix it"], "{agent}");
        }
    }

    #[test]
    fn a_chat_says_which_joined_since_whether_its_agent_was_given_them_or_has_them_below() {
        let since = |folder: &str, all: &[&str], had: &[&str]| folders(folder, all).since(&had.iter().map(|one| (*one).to_owned()).collect::<Vec<_>>());
        let said = |folder: &str, all: &[&str], had: &[&str]| since(folder, all, had).joined("Codex");
        assert_eq!(said("/dev/web", &["/dev/web", "/dev/server"], &["/dev/web"]).unwrap(), "server was added. Codex has it from the next message on.");
        assert_eq!(said("/dev/web", &["/dev/web", "/dev/server", "/dev/docs", "/srv/api"], &["/dev/web"]).unwrap(), "server, docs and api were added. Codex has them from the next message on.");
        assert_eq!(said("/dev/acme", &["/dev/acme/web", "/dev/acme/api"], &["/dev/acme/web"]).unwrap(), "api was added. Codex has it from the next message on.");
        // Its own never joined, wherever the first of the others is.
        assert_eq!(said("/dev/web", &["/dev/web", "/dev/server"], &["/dev/server"]), None);
        assert!(since("/dev/web", &["/dev/web", "/dev/server"], &["/dev/web", "/dev/server"]).is_empty());
        // Of an agent that takes no folders, of these alone.
        assert_eq!(since("/dev/web", &["/dev/web", "/dev/server", "/dev/docs"], &["/dev/web", "/dev/server"]).told_only("Kimi").unwrap(), "Kimi was told where docs is. It may ask before it changes files there.");
    }

    #[test]
    fn a_chat_says_where_an_agent_has_only_our_words() {
        let told = |all: &[&str]| folders("/dev/web", all).told_only("Kimi");
        assert_eq!(told(&["/dev/web", "/dev/server"]).unwrap(), "Kimi was told where server is. It may ask before it changes files there.");
        assert_eq!(told(&["/dev/web", "/dev/server", "/dev/docs"]).unwrap(), "Kimi was told where server and docs are. It may ask before it changes files there.");
        // Below where it starts it has them.
        assert_eq!(told(&["/dev/web", "/dev/web/engine"]), None);
    }
}

//! What speaks with an agent, behind one narrow interface: the
//! conversation tells a driver what the person wants, and the driver
//! tells the conversation, as events, what the agent did. An agent is one
//! file beside this one.

pub mod acp;
pub mod alone;
pub mod antigravity;
pub mod asks;
pub mod asleep;
pub mod back;
pub mod calls;
pub mod claude;
pub mod codex;
pub mod coming;
pub mod fields;
pub mod process;
pub(in crate::chat) mod flows;
pub mod follow;
pub mod goal;
pub mod helper;
pub mod join;
pub mod joins;
pub mod dialect;
pub mod live;
pub mod nested;
mod offers;
pub mod open;
pub mod pi;
pub mod prompt;
pub mod servers;
pub mod setup;
pub mod side;
mod silence;
mod unstarted;
pub mod socket;
pub mod transcript;
pub mod watch;

/// A step: its verb, what it is called while it is done and after, what it
/// is about, and how far it is.
fn step(verb: &str, titles: (&str, &str), what: &str, state: &str) -> J {
    let title = if state == "doing" { titles.0 } else { titles.1 };
    J::obj().with("kind", "step").with("verb", verb).with("title", title).with("what", what).with("state", state)
}

/// The first line of something longer, as of what a sub-agent is told.
fn line(text: &str) -> &str {
    text.trim().lines().next().unwrap_or_default()
}

/// The `cd` a command begins with, before `&&` or `;`.
struct Goes<'a> {
    /// Into which folder, as the shell reads its name, and as it is written.
    to: String,
    name: &'a str,
    /// What is written behind that name, and the command that comes then.
    behind: &'a str,
    then: &'a str,
}

/// Where a command goes first. None when it begins otherwise.
fn goes(command: &str) -> Option<Goes<'_>> {
    let rest = command.trim_start().strip_prefix("cd")?;
    if !rest.starts_with([' ', '\t']) {
        return None;
    }
    let rest = rest.trim_start();
    // The folder named, as the shell reads it.
    let (to, behind) = if let Some(quoted) = rest.strip_prefix('"') {
        let end = quoted.find('"')?;
        (quoted[..end].to_owned(), &quoted[end + 1..])
    } else if let Some(quoted) = rest.strip_prefix('\'') {
        let end = quoted.find('\'')?;
        (quoted[..end].to_owned(), &quoted[end + 1..])
    } else if rest.starts_with("$(") {
        let end = rest.find(')')?;
        (rest[..=end].to_owned(), &rest[end + 1..])
    } else {
        let mut target = String::new();
        let mut chars = rest.char_indices();
        let mut end = rest.len();
        while let Some((at, c)) = chars.next() {
            match c {
                '\\' => target.extend(chars.next().map(|(_, c)| c)),
                ' ' | '\t' | ';' | '&' => {
                    end = at;
                    break;
                }
                c => target.push(c),
            }
        }
        (target, &rest[end..])
    };
    let then = behind.trim_start();
    let then = then.strip_prefix("&&").or_else(|| then.strip_prefix(';'))?.trim_start();
    (!then.is_empty()).then(|| Goes { to, name: &rest[..rest.len() - behind.len()], behind, then })
}

/// A folder by one name, as the Mac has two for `/tmp`.
fn bare(folder: &str) -> &str {
    let folder = folder.trim_end_matches('/');
    folder.strip_prefix("/private").filter(|rest| rest.starts_with("/tmp") || rest.starts_with("/var")).unwrap_or(folder)
}

/// Whether two names are of one folder.
pub fn same_folder(one: &str, other: &str) -> bool {
    bare(one) == bare(other)
}

/// A command without the `cd` into the chat's own folder it begins with,
/// as agents write in front of nearly every command in a worktree:
/// `cd "/…/orbit" && python3 -m unittest` is `python3 -m unittest`. Also
/// `cd "$(git rev-parse --show-toplevel)"`, quoted or not, before `&&` or
/// `;`. None when it begins otherwise.
pub fn short<'a>(command: &'a str, folder: &str) -> Option<&'a str> {
    let goes = goes(command)?;
    let ours = !bare(folder).is_empty() && bare(&goes.to) == bare(folder);
    (goes.to == "$(git rev-parse --show-toplevel)" || ours).then_some(goes.then)
}

/// Where the command that `line` begins with ends, or with `word` its first
/// word: what stands in quotes or in brackets is of it. None for one that is
/// not closed.
fn ends(line: &str, word: bool) -> Option<usize> {
    let (mut quote, mut deep) = (None, 0);
    let mut chars = line.char_indices();
    while let Some((at, c)) = chars.next() {
        match (c, quote) {
            ('\\', None | Some('"')) => drop(chars.next()),
            (c, Some(open)) => quote = (c != open).then_some(open),
            ('\'' | '"' | '`', None) => quote = Some(c),
            ('(', None) => deep += 1,
            (')', None) => deep -= 1,
            (';' | '\n' | '&' | '|', None) if deep == 0 => return Some(at),
            (' ' | '\t', None) if word && deep == 0 => return Some(at),
            _ => {}
        }
    }
    (quote.is_none() && deep == 0).then_some(line.len())
}

/// What comes after the first thing in `command` that only prepares the rest:
/// a remark, how the shell behaves (`set -e;`), a name it is given
/// (`export NAME=value;`, `NAME=value`). A name given what has to be run
/// first is none.
fn prepares(command: &str) -> Option<&str> {
    if command.starts_with('#') {
        return Some(command.split_once('\n')?.1.trim_start());
    }
    let first = &command[..ends(command, true)?];
    let shell = matches!(first, "export" | "set" | "setopt" | "unset" | "unsetopt" | "shopt");
    let end = if shell { ends(command, false)? } else { first.len() };
    let runs = |words: &str| words.contains("$(") || words.contains('`');
    if runs(&command[..end]) || !shell && !names(first) {
        return None;
    }
    let then = command[end..].trim_start_matches([' ', '\t']);
    let over = then.strip_prefix("&&").or_else(|| then.strip_prefix([';', '\n']));
    let then = if shell { over? } else { over.or_else(|| (!then.starts_with(['&', '|'])).then_some(then))? };
    Some(then.trim_start())
}

/// Whether a word gives a name its value.
fn names(word: &str) -> bool {
    let name = word.split_once('=').map(|(name, _)| name).filter(|name| !name.starts_with(|c: char| c.is_ascii_digit()));
    name.is_some_and(|name| !name.is_empty() && name.chars().all(|c| c == '_' || c.is_ascii_alphanumeric()))
}

/// A command without what it only prepares before it runs something, for the
/// line that names it: `export LC_ALL=C; S=/tmp/out; ls "$S"` is `ls "$S"`.
pub fn prepared(command: &str) -> &str {
    let mut rest = command.trim_start();
    while let Some(then) = prepares(rest).filter(|then| !then.is_empty()) {
        rest = then;
    }
    rest
}

/// A command that goes into one of the project's `repositories` first, with
/// the way there from the chat's folder in place of the whole path, for which
/// a narrow line has no room: `cd "/…/server" && npm test` is
/// `cd ../server && npm test`. Typed there it does the same. None where it
/// goes elsewhere, or where the way is no shorter.
pub fn beside<'a>(command: &str, folder: &str, repositories: impl FnOnce() -> &'a [String]) -> Option<String> {
    let goes = goes(command).filter(|goes| goes.to.starts_with('/') && folder.starts_with('/'))?;
    let to = bare(&goes.to);
    if !repositories().iter().any(|one| bare(one) == to) {
        return None;
    }
    let way = quoted(&way(bare(folder), to));
    // One that begins so is an option to `cd`.
    (!way.starts_with('-') && way.chars().count() < goes.name.chars().count()).then(|| format!("cd {way}{}", goes.behind))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_path_at_the_start_is_no_command() {
        for path in ["/etc/hosts is wrong", "/tmp/a.txt", "/src/main.rs\nsecond line", "// a comment"] {
            assert!(super::begins_with_a_path(path), "{path}");
        }
        for words in ["/compact", "/compact keep docs/a.md", "/plugin:do it", "docs/a.md", "", "/"] {
            assert!(!super::begins_with_a_path(words), "{words}");
        }
    }

    #[test]
    fn a_command_is_named_without_going_into_the_chats_own_folder_first() {
        let folder = "/private/tmp/ml/Moonship Workspaces/orbit-05598913/write-a-function";
        let short = |command: &str| super::short(command, folder).map(str::to_owned);
        assert_eq!(short(&format!("cd \"{folder}\" && python3 -m unittest discover -s tests")).as_deref(), Some("python3 -m unittest discover -s tests"));
        assert_eq!(short("cd '/tmp/ml/Moonship Workspaces/orbit-05598913/write-a-function/'; ls -la").as_deref(), Some("ls -la"));
        assert_eq!(short("cd /private/tmp/ml/Moonship\\ Workspaces/orbit-05598913/write-a-function && git status").as_deref(), Some("git status"));
        assert_eq!(short("cd \"$(git rev-parse --show-toplevel)\" && cargo test").as_deref(), Some("cargo test"));
        assert_eq!(short("cd $(git rev-parse --show-toplevel); cargo test").as_deref(), Some("cargo test"));
        // Another folder, a cd alone, or no cd: as it is.
        assert_eq!(short("cd /tmp && ls"), None);
        assert_eq!(short(&format!("cd \"{folder}\"")), None);
        assert_eq!(short("cdk deploy && ls"), None);
        assert_eq!(short("python3 -m unittest"), None);
    }

    #[test]
    fn a_command_is_named_without_what_it_only_prepares() {
        for (command, named) in [
            ("export LC_ALL=C; S=/tmp/out; ls \"$S\"", "ls \"$S\""),
            ("RUST_BACKTRACE=1 NAME='a b' cargo test", "cargo test"),
            ("set -euo pipefail\n# The tests alone.\ncargo test", "cargo test"),
            ("setopt nullglob && ls *.rs", "ls *.rs"),
            ("export A=\"x; y\" B=2 && make -j4", "make -j4"),
            // What gives a name its value is run, and is said.
            ("OUT=$(cargo test 2>&1); echo \"$OUT\"", "OUT=$(cargo test 2>&1); echo \"$OUT\""),
            ("export V=$(git rev-parse HEAD); make", "export V=$(git rev-parse HEAD); make"),
            // Nothing else is there to be named, and what is no name of one.
            ("S=1", "S=1"),
            ("export LC_ALL=C;", "export LC_ALL=C;"),
            ("cd /tmp && ls", "cd /tmp && ls"),
            ("[ a = b ] && ls", "[ a = b ] && ls"),
            ("setup=1x.sh; ./run 'it", "./run 'it"),
            ("NAME='open", "NAME='open"),
            ("dd if=/dev/zero of=x", "dd if=/dev/zero of=x"),
            ("A=1 | cat", "A=1 | cat"),
            ("", ""),
        ] {
            assert_eq!(super::prepared(command), named, "{command}");
        }
    }

    /// One that goes into another repository of the project says the way there
    /// from the chat's folder: what a person could type there, for the same.
    #[test]
    fn a_command_in_another_repository_is_named_with_the_way_there() {
        let all = ["/w/Acme Work/web", "/w/Acme Work/server", "/w/Acme Work/My App", "/w/Acme Work/web/engine", "/private/tmp/lab/it's", "/w/-x", "/other/disk/far/away/docs"].map(str::to_owned);
        let said = |folder: &str, command: &str| super::beside(command, folder, || &all);
        let from = |folder: &'static str| move |command: &str| said(folder, command);
        let web = from("/w/Acme Work/web");
        assert_eq!(web("cd \"/w/Acme Work/server\" && npm test").as_deref(), Some("cd ../server && npm test"));
        // As it is written, but for the folder.
        assert_eq!(web("cd '/w/Acme Work/server/'; npm test -- \"a  b\"\nls").as_deref(), Some("cd ../server; npm test -- \"a  b\"\nls"));
        assert_eq!(web(" cd  /w/Acme\\ Work/server&&npm test").as_deref(), Some("cd ../server&&npm test"));
        // A name a shell would read as something else stands in quotes.
        assert_eq!(web("cd \"/w/Acme Work/My App\" && npm test").as_deref(), Some("cd '../My App' && npm test"));
        assert_eq!(from("/tmp/lab/web")("cd \"/tmp/lab/it's\" && ls").as_deref(), Some(r"cd '../it'\''s' && ls"));
        // One inside the other, either way, and a chat above them all.
        assert_eq!(web("cd \"/w/Acme Work/web/engine\" && make").as_deref(), Some("cd engine && make"));
        assert_eq!(from("/w/Acme Work/web/engine")("cd \"/w/Acme Work/web\" && make").as_deref(), Some("cd .. && make"));
        assert_eq!(from("/w/Acme Work")("cd \"/w/Acme Work/server\" && npm test").as_deref(), Some("cd server && npm test"));
        // Where the way is as long as the whole path, or an option to `cd`,
        // it stays.
        assert_eq!(web("cd /other/disk/far/away/docs && ls"), None);
        assert_eq!(from("/w")("cd /w/-x && ls"), None);
        // So does whatever is no repository's own folder, a cd alone, and
        // one written as a way already.
        for as_it_is in ["cd \"/w/Acme Work/server/api\" && npm test", "cd \"/w/Acme Work/serve\" && npm test", "cd \"/w/Acme Work\" && npm test", "cd \"/w/Acme Work/server\"", "cd ../server && npm test", "cd \"/w/Acme Work/server\"/api && ls", "npm test"] {
            assert_eq!(web(as_it_is), None, "{as_it_is}");
        }
        assert_eq!(said("", "cd \"/w/Acme Work/server\" && npm test"), None);
    }

    /// One rule for every agent (0.29): a picture of at most 5 MB whole, a
    /// larger one by its path with words that say so, every picture by its
    /// path to an agent that takes none, and a file that cannot be read
    /// refused.
    #[test]
    fn a_picture_goes_whole_up_to_five_mb_and_by_its_path_past_that_with_words() {
        use super::J;
        let dir = std::env::temp_dir().join(format!("ms-given-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = |name: &str, kind: &str, size: u64| {
            let path = dir.join(name);
            std::fs::File::create(&path).unwrap().set_len(size).unwrap();
            J::obj().with("name", name).with("type", kind).with("path", path.display().to_string())
        };
        let (shot, orbit, notes) = (file("shot.png", "image/png", 5 << 20), file("orbit.png", "image/png", (12 << 20) + 1), file("notes.txt", "text/plain", 9 << 20));
        let at = dir.display().to_string();
        let (pictures, words) = super::given(&[shot.clone(), orbit.clone(), notes.clone()], true);
        assert_eq!(pictures.iter().map(|(kind, bytes)| (kind.as_str(), bytes.len())).collect::<Vec<_>>(), [("image/png", 5 << 20)]);
        assert_eq!(words, format!("\n\n[Attached file: {at}/orbit.png]\norbit.png, 12 MB, is given by its path.\n\n[Attached file: {at}/notes.txt]"));
        // An agent that takes no pictures is given each by its path; only
        // one past 5 MB is said to be so.
        let (pictures, words) = super::given(&[shot.clone(), orbit.clone()], false);
        assert!(pictures.is_empty());
        assert_eq!(words, format!("\n\n[Attached file: {at}/shot.png]\n\n[Attached file: {at}/orbit.png]\norbit.png, 12 MB, is given by its path."));
        assert_eq!(super::by_its_path(&file("wide.png", "image/png", (5 << 20) + 300_000)).as_deref(), Some("wide.png, 5.3 MB, is given by its path."));
        // Read here, or refused before anything goes.
        assert_eq!(super::readable(&[shot.clone(), notes]), Ok(()));
        let gone = J::obj().with("name", "gone.png").with("type", "image/png").with("path", format!("{at}/gone.png"));
        assert_eq!(super::readable(&[shot, gone]), Err("gone.png cannot be read where the agent runs: it is no longer there.".to_owned()));
        assert!(super::readable(&[J::obj().with("name", "folder").with("path", at.as_str())]).is_err_and(|why| why.ends_with("it is not a file.")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The value of member `name` in a line that does not read as JSON, found
/// by its text: a string's or a number's. So that a request that cannot be
/// read is still answered, and nothing waits for ever.
pub fn scanned(line: &str, name: &str) -> Option<J> {
    let at = line.find(&format!("\"{name}\""))? + name.len() + 2;
    let rest = line[at..].trim_start().strip_prefix(':')?.trim_start();
    if let Some(quoted) = rest.strip_prefix('"') {
        let end = quoted.find('"')?;
        return Some(J::Str(quoted[..end].to_owned()));
    }
    let number: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '-').collect();
    number.parse::<f64>().ok().map(J::Num)
}

/// Whether the agent may start in its folder, which it gets with the other
/// repositories of the project, and the card that asks the person where
/// neither the agent's record nor Moonship's says so.
#[derive(Debug)]
pub struct Gate {
    agent: crate::chat::trust::Agent,
    name: &'static str,
    folder: std::path::PathBuf,
    config: Option<std::path::PathBuf>,
    /// What is not trusted of it, as the last look found: the repositories,
    /// and where the folder lies in none that itself, or the project whose
    /// workspace it is.
    untrusted: Vec<std::path::PathBuf>,
    /// The card that asks now, and what it names: a yes is for that alone.
    card: Option<(String, Vec<std::path::PathBuf>)>,
    /// What the last card named.
    named: Vec<std::path::PathBuf>,
    /// What was found trusted, or said to be here: that holds for this chat,
    /// also where a yes could not be written down.
    trusted: Vec<std::path::PathBuf>,
    /// The project's repositories, as the last look found them.
    folders: Folders,
    asked: u32,
}

impl Gate {
    pub fn new(agent: crate::chat::trust::Agent, name: &'static str, folder: &str, config: Option<std::path::PathBuf>) -> Gate {
        let mut gate = Gate { agent, name, folder: folder.into(), config, untrusted: Vec::new(), card: None, named: Vec::new(), trusted: Vec::new(), folders: Folders::default(), asked: 0 };
        gate.look();
        gate
    }

    /// Asks the records again, about the repositories the project has now.
    pub fn look(&mut self) {
        let project = crate::chat::several::project(&self.folder);
        self.folders = project.as_ref().map_or_else(Folders::default, |project| Folders::new(project, &self.folder));
        let places = project.map_or_else(Vec::new, |project| crate::chat::several::of_project(project, &self.folder));
        self.untrusted = crate::chat::trust::untrusted(self.agent, &self.folder, &places, self.config.as_deref(), &mut self.trusted);
    }

    /// The project's repositories, as the last look found them.
    pub fn all(&self) -> &Folders {
        &self.folders
    }

    /// The project's repositories that the agent may have: those of the last
    /// look, but for any that nobody said yes to.
    pub fn folders(&self) -> Folders {
        self.folders.clone().only(|folder| !self.untrusted.contains(&crate::chat::trust::shown(folder)))
    }

    /// Whether the agent may start.
    pub fn open(&self) -> bool {
        self.untrusted.is_empty()
    }

    /// The card to set, if a folder is not trusted by now and no card asks
    /// already: one for all of them.
    pub fn ask(&mut self) -> Option<J> {
        if self.open() || self.card.is_some() {
            return None;
        }
        self.look();
        if self.open() {
            return None;
        }
        self.asked += 1;
        let id = format!("trust-{}-{}", self.asked, &crate::chat::journal_id()[..8]);
        let folders: Vec<String> = self.untrusted.iter().map(|folder| folder.display().to_string()).collect();
        self.card = Some((id.clone(), self.untrusted.clone()));
        self.named.clone_from(&self.untrusted);
        let why = if folders.len() > 1 {
            format!("{} can read, change and run files in these folders, and settings kept in them can run commands without asking.", self.name)
        } else {
            format!("{} can read, change and run files here, and settings kept in the folder can run commands without asking.", self.name)
        };
        let mut card = J::obj()
            .with("id", id)
            .with("kind", "ask")
            .with("of", "allow")
            .with("title", if folders.len() > 1 { "Do you trust these folders?" } else { "Do you trust this folder?" })
            .with("trust", true)
            .with("what", folders.join(", "))
            .with("why", why)
            .with("choices", J::Arr(vec![J::obj().with("id", "trust").with("name", "Trust and Go On").with("main", true), J::obj().with("id", "deny").with("name", "Don’t Trust").with("no", true)]))
            .with("state", "open");
        // A reader of before has them all in `what`.
        if folders.len() > 1 {
            card.set("folders", J::Arr(folders.into_iter().map(J::from).collect()));
        }
        Some(card)
    }

    /// The person's answer, if `ask` is this gate's card: whether they
    /// trust what it names. A yes is kept for the next chat there, and for
    /// nothing the card did not name: [`Gate::ask`] asks about that.
    pub fn answer(&mut self, ask: &str, choice: &str) -> Option<bool> {
        let (_, folders) = self.card.take_if(|(id, _)| id == ask)?;
        let yes = choice == "trust";
        if yes {
            for folder in folders {
                let _ = crate::chat::trust::remember(&folder);
                self.trusted.push(folder);
            }
            self.look();
        }
        Some(yes)
    }

    /// Whether what its card asks was answered with a yes elsewhere, so that
    /// nothing is left to ask here.
    pub fn answered(&mut self) -> bool {
        if self.card.is_some() {
            self.look();
        }
        self.open() && self.card.take().is_some()
    }

    /// What these folders are called: none where they are the chat's own alone.
    fn called(&self, folders: &[std::path::PathBuf]) -> Vec<String> {
        let last = |folder: &std::path::PathBuf| folder.file_name().map_or_else(|| folder.display().to_string(), |name| name.to_string_lossy().into_owned());
        match folders {
            [own] if *own == crate::chat::trust::shown(&self.folder) => Vec::new(),
            folders => folders.iter().map(last).collect(),
        }
    }

    /// Why nothing can be asked of the agent beside a message yet.
    pub fn closed(&self) -> String {
        match self.called(&self.untrusted).as_slice() {
            [] => format!("{} has not started here: its folder is not trusted yet.", self.name),
            [name] => format!("{} has not started here: the folder {name} is not trusted yet.", self.name),
            names => format!("{} has not started here: the folders {} are not trusted yet.", self.name, crate::chat::several::named(names.iter().map(String::as_str))),
        }
    }

    /// What the chat says after a no: of an agent that `runs` already, which
    /// goes on without the folder, that the message did not go to it.
    pub fn refused(&self, runs: bool) -> J {
        let why = match self.called(&self.named).as_slice() {
            [] => "Its folder is not trusted.".to_owned(),
            [name] => format!("The folder {name} is not trusted."),
            names => format!("The folders {} are not trusted.", crate::chat::several::named(names.iter().map(String::as_str))),
        };
        let what = if runs { "did not get the message" } else { "was not started" };
        J::obj().with("id", format!("{UNTRUSTED}{}", self.asked)).with("kind", "note").with("tone", "bad").with("text", format!("{} {what}. {why}", self.name))
    }
}

/// How the id of what a chat says after a no begins.
pub const UNTRUSTED: &str = "note-untrusted-";

/// What a card says when the agent gave only part of what it asks to do.
pub const PARTIAL: &str = "The agent does not say more.";

/// A plan an agent asks to start on, as a text of the conversation: it
/// stands over the card that asks, which names it in `plan`.
fn plan_text(id: &str, plan: &str) -> J {
    J::obj().with("id", id).with("kind", "text").with("text", plan).with("plan", true)
}

/// The longest plan in a file that a chat shows, in bytes.
const PLAN: u64 = 256 << 10;

/// The plan an agent keeps in a file, if a chat can show it whole.
fn plan_file(path: &std::path::Path) -> Option<String> {
    std::fs::metadata(path).ok().filter(|meta| meta.is_file() && meta.len() <= PLAN)?;
    let plan = std::fs::read_to_string(path).ok()?;
    let plan = plan.trim();
    (!plan.is_empty()).then(|| plan.to_owned())
}

use super::js::J;
use super::talk::Back;
use crate::agents::folders::Folders;
use crate::mcp_list::given::quoted;
use crate::projects::repositories::way;
use std::os::fd::RawFd;
use std::time::Instant;

/// What a driver tells the conversation.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// An item, new or whole again: the contract's shape, with `id` and
    /// `kind`; `at` and `turn` are given where the driver leaves them out.
    Set(J),
    /// The same, right above the item with this id, and in no turn.
    Above(J, String),
    /// Words added to an item's `text`, or output to its `out`.
    Grow { id: String, field: &'static str, text: String },
    /// What the tool of step `step` was given and gave, whose server has a page
    /// for that (0.53): it is shown under the step.
    App { step: String, call: crate::chat::visuals::apps::Call },
    /// What the command of step `step` printed since it was told last (0.52),
    /// one of this chat or of a sub-agent's conversation that is open. Where
    /// some before it is left out, how many bytes there are before it.
    Prints { step: String, text: String, before: Option<u64> },
    Gone(Vec<String>),
    /// The user message with this id is typed, and is given to the agent next:
    /// from here on it may have gone. Told by a driver that `types`.
    Goes(String),
    /// The agent has the user message with this id: it echoed or started it.
    Sent(String),
    /// The agent may have it: it was written and the agent was lost before
    /// it said.
    Unsure(String),
    /// Whether the agent has the user message with this id and has not read
    /// it yet: it waits in the agent's own program until the step that runs
    /// is over, or the turn (0.48).
    Waits(String, bool),
    /// The user message with this id waited there and begins the turn that
    /// comes next: it stands after all that was said before. Told `again` as
    /// the record is read again, it stands there already.
    Begins { id: String, again: bool },
    /// The agent will never read it: back to the head of the queue.
    Unread(String),
    /// It was asked for the message back (`Driver::withdraw`), and has read it
    /// or is about to: it stays where it is (0.55).
    Kept(String),
    /// What the sub-agent of step `step` is at, where what it does is told in
    /// no items of this chat (0.48): its own steps under way, the newest
    /// first, each with when it `began`, else what it did last, and when that
    /// was. With none of them, nothing is known of it.
    Inside { step: String, own: Vec<J>, last: f64 },
    /// What is known now of the sub-agent of step `step` (0.51), as its step
    /// tells it (`agent`): what is not named here stays as it was told.
    Agent { step: String, more: J },
    /// It was never given to the agent, whose process did not start: it
    /// failed, and may be sent again.
    NotSent(String),
    /// The agent will not start: every message waiting for it failed.
    NotStarted,
    /// The person asks once more after that: what it kept from the agent
    /// waits for it again, each at its place.
    WaitsAgain,
    /// The running turn ended: done, stopped, failed or unknown.
    Ended(&'static str),
    /// The person stopped the agent in its own program before it said
    /// anything to what they had asked (0.52): that goes with its turn next,
    /// and no turn is left to tell of the stop.
    Stopped,
    /// The agent's program is gone, and what it had at work in the background
    /// with it (0.51): those steps, the oldest first, told as they ended
    /// before.
    Lost(Vec<String>),
    /// The agent took up the messages `sent` into the running turn (their
    /// ids, oldest first) as a turn of their own, as its record has them
    /// (0.29): the running turn ended there, cut short by them where `cut`,
    /// else as they came.
    Anew { cut: bool, sent: Vec<String> },
    /// What the driver knows of the state: `phase` (only starting,
    /// compacting or ended), `options`, `can`, `context`, `limit`,
    /// `signin`, `form`, `doing`. Merged into what it told before; a null
    /// takes a member back. `usedUp: true`, told once and not kept, says
    /// that the plan stops the turn that runs, which ends failed next.
    State(J),
    /// The agent's own id of this conversation, for its resume.
    Session(String),
    /// What the chat now goes on with, as if the person had chosen it:
    /// the mode Claude went back to after an approved plan.
    Chosen(&'static str, String),
    /// A change to the chat's head, on the disk before the next tick: how
    /// many times a new workspace's setup began and ended.
    Head(J),
    /// The answer to a request of a panel's that the driver took to answer
    /// later (`Driver::asks`, 0.29): its key, and what it says or why not.
    Answer(String, Result<J, open::Refusal>),
    /// The copy that `Driver::open` goes on with is made, and is this
    /// conversation of the agent's: it is on the disk that one goes back to
    /// it before the agent's program is asked to open it, which the driver
    /// does in a later `tick`. An agent that goes back within the one
    /// conversation makes none, and says nothing here.
    Copied(String),
    /// What `Driver::open` began is over: the agent's program shows this
    /// conversation now, and the driver follows it, which may be the one it
    /// showed, gone back within; or it shows what it showed before, for
    /// this.
    Opened(Result<String, open::Refusal>),
}

/// A user message on its way to the agent.
#[derive(Debug)]
pub struct Message<'a> {
    pub id: &'a str,
    /// The client's key, a UUID: the agent's own id of the message where it
    /// takes one.
    pub key: &'a str,
    pub text: &'a str,
    pub files: &'a [J],
    /// Read at the agent's next step, inside the running turn.
    pub steer: bool,
    /// The person wrote it, not a program, a scheduled task or a part of
    /// Moonship.
    pub person: bool,
}

/// What became of a message that is to be taken back from the agent, which has
/// not read it (0.55).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Withdrawn {
    /// It is not to be had any more.
    No,
    /// It cannot be, for this reason, a whole sentence for the person.
    Not(&'static str),
    /// It is taken back: nothing of it had been written.
    Done,
    /// The agent is asked for it.
    Asked,
}

/// Why what a person said or chose isn't taken where a conversation goes on
/// in its Terminal.
pub const ELSEWHERE: &str = "The Terminal shows something else now.";

/// What an agent's own record says its program holds (parity).
#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    /// The conversation, and since when, in seconds since 1970, where it
    /// says.
    Holds(String, Option<u64>),
    /// It left its conversation to the background, where a job of its own
    /// goes on in it as this one, where that is known.
    Away(Option<String>),
}

/// Reads what the agent's own record of program `pid`, started at `begun`,
/// says it holds now: on a thread, away from the chat's loop.
pub type Recorder = fn(crate::sys::Pid, std::time::SystemTime) -> Option<Said>;

/// Beside the name that an agent tells of its conversation: a person gave it,
/// it is not one that the agent made of what was said first.
pub const BY_PERSON: &str = "byPerson";

/// The agent calls its conversation `name`, which a person gave it or not.
fn called(name: &str, by_person: bool) -> Event {
    let told = J::obj().with("title", name);
    Event::Head(if by_person { told.with(BY_PERSON, true) } else { told })
}

pub trait Driver {
    /// Whether the agent works, in a turn or in the background: a chat
    /// is quiet only when not.
    fn busy(&self) -> bool {
        false
    }
    /// The chat has been quiet long enough: the agent's process ends, if it
    /// has one, and the next message starts it again. True if it had one.
    fn rest(&mut self) -> bool {
        false
    }
    /// The agent's own program, to go on in the Terminal: its process here
    /// is ended first, and proven gone.
    fn terminal(&mut self) -> Result<std::process::Command, String> {
        Err("This agent cannot go on as a Terminal.".into())
    }
    /// Whether its turn goes on through a change of form: the agent's own
    /// program joins the conversation where it is, so nobody is asked to
    /// stop it first, and what it does comes here either way.
    fn keeps(&self) -> bool {
        false
    }
    /// Whether a message sent into a turn begins a turn of its own in the
    /// agent's record (0.29): its files are then kept before it goes, as
    /// for one sent while nothing runs, and it can be gone back to.
    fn steers_anew(&self) -> bool {
        false
    }
    /// Back from the Terminal: how to read what was said there since the
    /// message with key `after`, as items; it runs on a thread of its own.
    /// An item `{"unread":true}` among them says it could not be read.
    fn reader(&mut self, _after: Option<&str>) -> Box<dyn FnOnce() -> Vec<J> + Send> {
        Box::new(Vec::new)
    }
    /// parity (0.29): how the agent's own program in the Terminal form names
    /// itself where it tells how its conversation is resumed ("claude",
    /// "codex", "pi"): none where it does not tell.
    fn tells(&self) -> Option<&'static str> {
        None
    }
    /// How the conversation the agent's own program holds is read in its
    /// own record, kept apart from what it tells (Claude Code's
    /// `sessions/PID.json`): read now and then while that program runs.
    fn recorder(&self) -> Option<Recorder> {
        None
    }
    /// Back from the Terminal form, which holds another conversation than
    /// this: `session`, or "" for a new one where nothing was said yet. The
    /// chat goes on in it from here.
    fn take_up(&mut self, _session: &str) -> Result<(), String> {
        Err("This agent cannot take up another conversation.".into())
    }
    /// Whether a message must wait before it goes to the agent: the last
    /// process is not proven gone yet.
    fn blocked(&self) -> bool {
        process::leaving()
    }
    /// Whether nothing but a word of the person ends that it is blocked, as
    /// their yes to its folder: hours may pass, and nobody looks for it
    /// meanwhile.
    fn waits_for_person(&self) -> bool {
        false
    }
    /// A message waits for the agent, which may not start: it asks.
    fn waiting(&mut self) {}
    /// What the chat is called, where the next message begins a conversation
    /// with what was said before it: that one is called so with its agent, too.
    fn goes_by(&mut self, _name: &str) {}
    /// Whether messages wait there that something else holds, as a turn that
    /// was stopped does: they wake no agent that sleeps.
    fn holds(&mut self, _held: bool) {}
    /// Whether the conversation is to go on by itself at its plan's reset:
    /// what follows it in a Terminal does not end before that for want of
    /// somebody who looks.
    fn stays(&mut self, _ordered: bool) {}
    /// Whether sub-agents of it are at work. The row of its Terminal tells how
    /// many in every list, so what follows it there looks on with nobody in
    /// the chat, and does not end before they do.
    fn minds(&mut self, _at_work: bool) {}
    /// Whether the agent began with other MCP servers than the person's list
    /// gives it now, and takes them only as it begins: it rests before the
    /// next message then, where nothing runs, and begins with these.
    fn outdated(&mut self) -> bool {
        false
    }
    /// A message is about to go: which repositories the project has is read
    /// again where the agent would start for it, so that one that joined
    /// since is asked about first.
    fn about(&mut self) {}
    /// The descriptors the program waits on for this driver.
    fn fds(&self) -> Vec<RawFd> {
        Vec::new()
    }
    /// One of `fds` can be read.
    fn ready(&mut self, _fd: RawFd) {}
    /// When the driver next wants `tick`.
    fn wake(&self) -> Option<Instant> {
        None
    }
    fn tick(&mut self, _now: Instant) {}
    fn events(&mut self) -> Vec<Event>;
    /// Gives the agent a message: true when this begins a turn.
    fn send(&mut self, message: &Message) -> Result<bool, String>;
    /// The person's answer to an ask, before the card closes: whether the
    /// agent has the words given with it, too. Else they are the person's
    /// next message.
    fn answer(&mut self, ask: &J, answer: &J) -> Result<bool, String>;
    fn stop(&mut self, hard: bool) -> Result<(), String>;
    /// Takes back message `id` it was given, which it has not read: at once
    /// where nothing of it was written yet, else it asks the agent for it.
    /// Then `Event::Unread` says that it came back, and `Event::Kept` that it
    /// did not.
    fn withdraw(&mut self, _id: &str) -> Withdrawn {
        Withdrawn::No
    }
    fn option(&mut self, id: &str, value: &J) -> Result<(), String>;
    fn act(&mut self, item: &J, action: &str) -> Result<(), String>;
    fn commands(&mut self) -> J {
        J::Arr(Vec::new())
    }
    /// A request of the chat's panels (0.29) that asks the agent itself:
    /// `what` is its `do`. Answered now, or later with `Event::Answer` and
    /// `key`; a driver that cannot says so.
    fn asks(&mut self, _key: &str, _what: &str, _request: &J) -> Result<Option<J>, String> {
        Err(crate::chat::asked::NOT_HERE.into())
    }
    /// Whether it says now how the agent's MCP servers stand (0.53): one that
    /// follows a Terminal does where the agent there tells it.
    fn tells_servers(&self) -> bool {
        false
    }
    /// What the agent's program has of the person's list of MCP servers now,
    /// as this driver gave it.
    fn given(&self) -> crate::chat::holds::servers::Given {
        crate::chat::holds::servers::Given::default()
    }
    /// compact, clear or form.
    fn control(&mut self, what: &str, request: &J) -> Result<(), String>;
    /// Ends the agent: the program is ending.
    fn end(&mut self) {}
    /// The Terminal was closed, and this program ends at once: what works
    /// for the chat outside it is told to stop. What runs here is ended by
    /// its guard.
    fn closed(&mut self) {}
    /// Whether it follows a conversation that goes on in a Terminal: the
    /// program then keeps nothing, never keeps the computer awake, and
    /// gives way to a chat that starts there.
    fn follows(&self) -> bool {
        false
    }
    /// Whether it types messages in a Terminal, which may take a while where
    /// the agent asks something or is stopped, and tells as one goes
    /// (`Event::Goes`): until then the message has not gone for sure.
    fn types(&self) -> bool {
        false
    }
    /// The agent's conversation it follows now, where that may change
    /// while it follows: what it could not type is kept by that one.
    fn conversation(&self) -> Option<String> {
        None
    }
    /// The folder the agent's program in the Terminal keeps its records in,
    /// where that may be another account's than this program's own.
    fn home(&self) -> Option<std::path::PathBuf> {
        None
    }
    /// The profile that program was started through, by its id, or empty where
    /// through none (0.52): none where it does not run.
    fn profile(&self) -> Option<String> {
        None
    }
    /// The conversation goes on elsewhere (0.52): what its agent was to do
    /// here by itself, once its plan starts anew, it does not do any more.
    fn goes_on_elsewhere(&mut self) {}
    /// Whether what a client asks for the conversation with `session` is for
    /// this one: what a Terminal shows may have changed by the time it comes.
    fn serves(&mut self, _session: &str) -> bool {
        true
    }
    /// Whether the conversation is a Helper's, which an Agent opened: what
    /// waits its turn is kept in the Core's record and goes on from there,
    /// so the program gives on every message at once and sends none by
    /// itself.
    fn helper(&self) -> bool {
        false
    }
    /// Takes message `id`, which waits in that record, out of it, or says
    /// why not.
    fn take_back(&mut self, _id: &str) -> Result<(), String> {
        Err("It is not waiting any more.".into())
    }
    /// What is held in that record goes on.
    fn go_on(&mut self) -> Result<(), String> {
        Ok(())
    }
    /// Why what a client asks (`what` is its `do`) is not taken, said before
    /// any of it is done or kept; `inside` where a program in a Terminal
    /// asks.
    fn refuses(&self, _inside: bool, _what: &str, _request: &J) -> Option<String> {
        None
    }
    /// Whether the program is to end: what it showed is gone.
    fn over(&self) -> bool {
        false
    }
    /// How many clients the program has now.
    fn clients(&mut self, _count: usize) {}
    /// Where the conversation of the sub-agent whose step is `step` can be read
    /// (0.51), or that of the `member` of the run it is.
    fn side(&mut self, _step: &J, _member: Option<&str>) -> side::Lies {
        side::Lies::Inside
    }
    /// Where all sub-agents of the conversation are written down (0.52), where
    /// the chat may not be told of those that others began.
    fn sub_agents(&mut self) -> Option<nested::All> {
        None
    }
    /// The commands that run for sub-agents whose conversations are open and
    /// are told in no items of the chat (0.52): what they print is told as
    /// that of the chat's own.
    fn runs_beside(&mut self, _runs: Vec<live::Runs>) {}
    /// Once the agent it follows in a Terminal sleeps: its watch over that
    /// Terminal, and what the Core told. It rests from then on, with all it
    /// told; a message it was given and did not type goes back to the queue
    /// (`Event::Unread`).
    fn slept(&mut self) -> Option<(watch::Watch, watch::Told)> {
        None
    }
    /// The agent is awake again in the same conversation, as the Core `told`:
    /// it goes on with the new process, and takes its `watch` back; or says
    /// why it cannot yet, and rests on.
    fn woke(&mut self, _watch: &mut watch::Watch, _told: &watch::Told) -> Result<(), String> {
        Err(ELSEWHERE.into())
    }
    /// Whether the agent it followed was ended to be woken at once, as it heard
    /// no Stop: nobody has to.
    fn comes_back(&self) -> bool {
        false
    }
    /// Whether the agent sleeps: a message waits then for as long as nobody
    /// wakes it, and `wake` alone says when that is looked at again.
    fn asleep(&self) -> bool {
        false
    }
    /// Whether it can go back in its conversation to before a message of
    /// the person's, and begin a copy of the conversation at an answer.
    fn can_go_back(&self) -> bool {
        false
    }
    /// Whether it can go back to a message typed in the agent's own program
    /// in a Terminal too, which has no key.
    fn knows_typed(&self) -> bool {
        false
    }
    /// Whether it can go back to a message that was sent into a turn too
    /// (0.55): what was done in that turn before it stays.
    fn goes_into_turns(&self) -> bool {
        false
    }
    /// Whether nothing but work in the background keeps it busy: it can go
    /// back meanwhile (0.55).
    fn only_behind(&self) -> bool {
        false
    }
    /// Goes back to before the message of `back`, one of the person's: what
    /// came since is no longer the agent's, and the next message goes on from
    /// there. What the agent had stays its own, for an undo: the answer is
    /// what that needs beside the head as it was, `kept`.
    fn go_back(&mut self, _back: &Back) -> Result<J, String> {
        Err("This agent cannot go back in a conversation.".into())
    }
    /// Undoes `go_back` before a message went: `was` holds the head's
    /// `session`, `begun`, `fork` and `before` as they were, and what that
    /// `kept`.
    fn undo_back(&mut self, _was: &J) -> Result<(), String> {
        Err("This agent cannot go back in a conversation.".into())
    }
    /// Whether it can have the agent's own program, whose conversation it
    /// follows in a Terminal, show another one: a copy up to before a
    /// message, the one before again, a new one. The state's `can` then has
    /// `open::BACK` for the first two and `clear` for the last.
    fn opens(&self) -> bool {
        false
    }
    /// Whether the agent's own program can be asked to show `what` now, as
    /// far as that is known at once: asked before any file is taken back.
    fn may_open(&mut self, _what: &open::Open) -> Result<(), open::Refusal> {
        Ok(())
    }
    /// Has the agent's own program show `what`, begun here and over with one
    /// `Event::Opened`, `open::MOST` later at most. What it cannot do now is
    /// said at once, with nothing changed. Nothing else is asked of the
    /// driver meanwhile: the program keeps the messages that are sent, and
    /// gives them on once it is over.
    fn open(&mut self, _what: open::Open) -> Result<(), open::Refusal> {
        Err("This agent cannot go back in a conversation.".into())
    }
    /// Whether its conversation, as the agent's own record has it, stands at
    /// a going back that nothing followed: asked by a reader that begins,
    /// where one was kept (`went::found`). None where the record does not
    /// say, as where going back is another conversation.
    fn went_back(&self) -> Option<bool> {
        None
    }
    /// Whether `what` (`option` or `compact`) goes through the agent's own
    /// program in its Terminal, which takes a moment: asked by `asks` then,
    /// with its request, and answered once it is done.
    fn takes_a_moment(&self, _what: &str) -> bool {
        false
    }
    /// The step of a start that waits before its agent is there (0.50), where
    /// this is one: the program gives it its place once nothing is awaited.
    fn begins(&mut self) -> Option<&mut coming::Coming> {
        None
    }
}

/// How many letters of one state are told, and how many states.
const STATE: usize = 200;
const STATES: usize = 12;

/// What stands in the state as `status` (0.53): what an agent, or what works
/// in it, says of itself for now, each by its name for it, as one line. None
/// where all are empty.
pub fn states<'a>(all: impl IntoIterator<Item = (&'a str, &'a str)>) -> J {
    let line = |words: &str| {
        let words = crate::chat::failed::quoted(words).split_whitespace().collect::<Vec<_>>().join(" ");
        if words.chars().count() <= STATE { words } else { words.chars().take(STATE - 1).chain(['…']).collect() }
    };
    let told = all.into_iter().map(|(id, words)| (id, line(words))).filter(|(_, words)| !words.is_empty()).take(STATES);
    let told: Vec<J> = told.map(|(id, words)| J::obj().with("id", id).with("text", words)).collect();
    if told.is_empty() { J::Null } else { J::Arr(told) }
}

/// What a tool of the agent's printed, on its step: the last `most` bytes of
/// it, and how much there was before those, with the `left` that were left out
/// before.
fn printed(step: &mut J, out: &str, most: usize, left: f64) {
    let mut from = out.len().saturating_sub(most);
    while !out.is_char_boundary(from) {
        from += 1;
    }
    step.set("out", &out[from..]);
    let left = left + from as f64;
    if left > 0.0 {
        step.set("cut", left);
    } else {
        step.remove("cut");
    }
}

/// The most of a picture an agent is given whole (0.29): the least that
/// every provider behind the agents takes, so that no turn dies on a
/// provider's limit nor holds a picture's base64 past it in one line.
pub const PICTURE_MOST: u64 = 5 << 20;

/// Whether a message's file is of a kind of picture that models are shown.
/// Of any other a provider refuses the whole message (0.48).
fn shown(file: &J) -> bool {
    matches!(file.str("type"), Some("image/png" | "image/jpeg" | "image/gif" | "image/webp"))
}

/// Whether a message's file is a picture an agent is given whole: one of a
/// kind it is shown and of at most `PICTURE_MOST`, as its file is now.
pub fn whole(file: &J) -> bool {
    let path = file.str("path").unwrap_or_default();
    shown(file) && std::fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.len() <= PICTURE_MOST)
}

/// A picture given whole, read: its kind and its bytes. Kind and size are
/// looked at before a byte is read, and no more than `PICTURE_MOST` is.
pub fn picture(file: &J) -> Option<(String, Vec<u8>)> {
    use std::io::Read;
    if !whole(file) {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(file.str("path")?).ok()?.take(PICTURE_MOST + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= PICTURE_MOST).then(|| (file.str("type").unwrap_or_default().to_owned(), bytes))
}

/// What a message's words say of a picture larger than an agent is given
/// whole, or of a kind it is not shown, for the agent and, in the
/// conversation, for the person: "orbit.png, 12 MB, is given by its path."
pub fn by_its_path(file: &J) -> Option<String> {
    let path = file.str("path")?;
    if !file.str("type").is_some_and(|kind| kind.starts_with("image/")) {
        return None;
    }
    let name = file.str("name").filter(|name| !name.is_empty()).map(str::to_owned).or_else(|| std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()))?;
    if !shown(file) {
        return Some(format!("{name} is given by its path: no agent is shown a picture of its kind."));
    }
    let size = std::fs::metadata(path).map(|meta| meta.len()).ok().or_else(|| file.num("bytes").map(|n| n as u64))?;
    if size <= PICTURE_MOST {
        return None;
    }
    let mb = size as f64 / f64::from(1u32 << 20);
    let size = if mb < 10. { format!("{mb:.1} MB") } else { format!("{mb:.0} MB") };
    Some(format!("{name}, {size}, is given by its path."))
}

/// Words as they are typed into an agent's own prompt before Return: with a
/// space after a backslash at their end. Without one Claude Code and Pi take
/// it for the sign that the line goes on: they make a new line of Return, and
/// the words stay in the prompt. Both leave the space out of the message.
pub fn closed(words: &str) -> String {
    format!("{words}{}", if words.ends_with('\\') { " " } else { "" })
}

/// Whether `text` begins with a path and not with a command to the agent: a
/// second slash in its first word says so.
pub fn begins_with_a_path(text: &str) -> bool {
    text.strip_prefix('/').is_some_and(|rest| rest.split(char::is_whitespace).next().is_some_and(|word| word.contains('/')))
}

/// What follows a message's words for a file given by its path: the path,
/// and of a picture that is not given whole that it is so.
pub fn path_words(file: &J) -> String {
    let mut words = format!("\n\n[Attached file: {}]", file.str("path").unwrap_or_default());
    if let Some(said) = by_its_path(file) {
        words += &format!("\n{said}");
    }
    words
}

/// A message's files as an agent is given them, one rule for every agent
/// (0.29): a picture that is `whole` as such where the agent takes pictures
/// (`pictures`), every other file by its path after the message's
/// words (`path_words`). The pictures given whole, by their kind and bytes;
/// and the words that follow the message's.
pub fn given(files: &[J], pictures: bool) -> (Vec<(String, Vec<u8>)>, String) {
    let (mut given, mut words) = (Vec::new(), String::new());
    for file in files {
        match picture(file).filter(|_| pictures) {
            Some(picture) => given.push(picture),
            None => words += &path_words(file),
        }
    }
    (given, words)
}

/// Whether every file of a message can be read here, where its agent runs:
/// why not, in words, for the message to be refused before it is sent.
pub fn readable(files: &[J]) -> Result<(), String> {
    for file in files {
        let Some(path) = file.str("path") else { continue };
        let name = file.str("name").filter(|name| !name.is_empty()).unwrap_or(path);
        let opened = std::fs::File::open(path).and_then(|f| f.metadata());
        let why = match opened {
            Ok(meta) if meta.is_file() => continue,
            Ok(_) => "it is not a file",
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => "it is no longer there",
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => "it may not be read",
            Err(_) => "it cannot be opened",
        };
        return Err(format!("{name} cannot be read where the agent runs: {why}."));
    }
    Ok(())
}

/// A mode of the agent's as a choice of the field's one permission control
/// (0.29): in Moonship's words for every agent, by its `kind` ("ask",
/// "edits", "auto" or "full"), with what it means for this agent.
pub fn access_choice(id: &str, kind: &str, about: &str) -> J {
    let name = match kind {
        "ask" => "Ask Before Edits",
        "edits" => "Accept Edits",
        "auto" => "Auto",
        "full" => "Full Access",
        _ => kind,
    };
    J::obj().with("id", id).with("name", name).with("about", about).with("access", kind)
}

/// An option that is on or off (0.29), with what each of the two is called and
/// what it means, and what is `shown` of it while it is on.
pub fn switch(id: &str, name: &str, on: bool, shown: &str, choices: [(&str, &str); 2]) -> J {
    let choice = |(id, (name, about)): (&str, (&str, &str))| {
        let choice = J::obj().with("id", id).with("name", name);
        if about.is_empty() { choice } else { choice.with("about", about) }
    };
    let choices = ["on", "off"].into_iter().zip(choices).map(choice).collect();
    J::obj().with("id", id).with("name", name).with("value", if on { "on" } else { "off" }).with("shown", if on { shown } else { "" }).with("choices", J::Arr(choices))
}

/// The switch of Fast Mode (0.51), in the same words for every agent.
pub fn fast_mode(on: bool) -> J {
    switch("fast", "Fast Mode", on, "Fast", [("Answer Faster", "The same model answers sooner, and costs more"), ("Answer at Its Usual Speed", "")])
}

/// The agent's mode that plans first and changes nothing, beside them: the
/// switch by the control.
pub fn plan_choice(id: &str, about: &str) -> J {
    J::obj().with("id", id).with("name", "Plan First").with("about", about).with("plan", true)
}

//! What a computer answers about the places it has for work, about a
//! repository, a folder, what another computer would not get, and a project
//! on its way: the words of `projects` the page of a start asks.
use crate::app::projects::{array, number, read, text};
use crate::json::{Kind, Value};

fn holds(body: &str, value: &Value, key: &str) -> bool {
    value.get(key).is_some_and(|flag| matches!(flag.kind, Kind::Bool) && &body[flag.start..flag.end] == "true")
}

fn long(body: &str, value: &Value, key: &str) -> u64 {
    value.get(key).filter(|n| matches!(n.kind, Kind::Number)).and_then(|n| body[n.start..n.end].parse().ok()).unwrap_or(0)
}

fn words(value: &Value, key: &str) -> String {
    text(value, key).unwrap_or_default()
}

fn all(value: &Value, key: &str) -> Vec<String> {
    array(value, key).unwrap_or_default().iter().filter_map(Value::as_str).filter(|word| !word.is_empty() && !word.chars().any(char::is_control)).map(str::to_owned).collect()
}

/// What a computer has for new work: `projects places`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Places {
    pub home: String,
    /// Where its projects are, and whether that folder is there yet.
    pub usual: String,
    pub usual_there: bool,
    /// Where the last ones went, the newest first.
    pub last: Vec<String>,
    /// The folders work without a project is offered in.
    pub general: Vec<String>,
    pub git: bool,
    /// The line that installs Git, where one is known.
    pub install: String,
    /// The account signed in to GitHub there: empty for none, and none where
    /// it has no `gh`.
    pub github: Option<String>,
    pub folders: Vec<Found>,
}

/// A folder of a computer that is in no list of projects yet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub folder: String,
    pub origin: String,
    pub remotes: Vec<String>,
    pub git: bool,
    /// The agents that worked in it, and when one did last.
    pub agents: Vec<String>,
    pub last: u64,
}

impl Places {
    pub fn read(body: &str) -> Option<Self> {
        let root = read(body)?;
        let found = |v: &Value| Some(Found { folder: text(v, "folder")?, origin: words(v, "origin"), remotes: all(v, "remotes"), git: holds(body, v, "git"), agents: all(v, "agents"), last: long(body, v, "last") });
        Some(Self {
            home: text(&root, "home")?,
            usual: text(&root, "usual")?,
            usual_there: holds(body, &root, "usualThere"),
            last: all(&root, "last"),
            general: all(&root, "general"),
            git: holds(body, &root, "git"),
            install: words(&root, "gitInstall"),
            github: text(&root, "github"),
            folders: array(&root, "folders").unwrap_or_default().iter().filter_map(found).collect(),
        })
    }
}

/// A repository on a person's GitHub, as `owner/name`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Repository {
    pub name: String,
    pub private: bool,
}

/// `projects repositories --all`, and `--find`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Repositories {
    pub login: String,
    pub all: Vec<Repository>,
}

impl Repositories {
    pub fn read(body: &str) -> Option<Self> {
        let root = read(body)?;
        let one = |v: &Value| text(v, "name").filter(|name| name.contains('/')).map(|name| Repository { name, private: holds(body, v, "private") });
        Some(Self { login: words(&root, "login"), all: array(&root, "repositories")?.iter().filter_map(one).collect() })
    }
}

/// Whether a repository can be cloned there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reach {
    #[default]
    Open,
    /// Its server gives it to nobody who asks from there, whichever way was
    /// tried; or it says that there is none.
    Refused,
    /// Nothing came for a while: that stops no start.
    Silent,
    /// Nothing is in it yet.
    Empty,
    /// The computer has no Git.
    NoGit,
}

/// What would let a computer read a repository it cannot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SignIn {
    #[default]
    Nothing,
    GitHub,
    Key,
}

/// A repository as the computer that would clone it sees it: `projects look`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub reach: Reach,
    /// What the server said, in one line.
    pub why: String,
    pub origin: String,
    /// The branch it starts on, the one a link leads to, and where its pull
    /// request comes from.
    pub default: String,
    pub branch: String,
    pub sign_in: SignIn,
    /// Where it would go, and whether that has the owner's name in it because
    /// another folder has the repository's.
    pub folder: String,
    pub by_owner: bool,
}

impl Look {
    pub fn read(body: &str) -> Option<Self> {
        let root = read(body)?;
        let reach = match root.get("state")?.as_str()? {
            "open" => Reach::Open,
            "refused" | "missing" => Reach::Refused,
            "empty" => Reach::Empty,
            "nogit" => Reach::NoGit,
            // A word of later is no refusal.
            _ => Reach::Silent,
        };
        let sign_in = match root.get("signIn").and_then(Value::as_str) {
            Some("github") => SignIn::GitHub,
            Some("key") => SignIn::Key,
            _ => SignIn::Nothing,
        };
        let branch = root.get("pull").map(|pull| words(pull, "branch")).filter(|branch| !branch.is_empty()).unwrap_or_else(|| words(&root, "branch"));
        Some(Self { reach, why: words(&root, "why"), origin: words(&root, "origin"), default: words(&root, "default"), branch, sign_in, folder: words(&root, "folder"), by_owner: holds(body, &root, "byOwner") })
    }
}

/// What stands in a folder's place already.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Taken {
    #[default]
    Nothing,
    Project,
    Folder,
    File,
}

/// A folder that is not there yet, as its computer sees it: `projects check`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Check {
    pub folder: String,
    pub taken: Taken,
    /// The folders above it that would be made.
    pub makes: Vec<String>,
    pub writes: bool,
    /// The repository or the project it would lie in.
    pub inside: String,
    /// It is there, with nothing in it.
    pub empty: bool,
    /// The repository around it that is added in its place, by its folder and
    /// its name.
    pub adds: Option<(String, String)>,
}

impl Check {
    pub fn read(body: &str) -> Option<Self> {
        let root = read(body)?;
        let taken = match root.get("taken").and_then(Value::as_str) {
            Some("project") => Taken::Project,
            Some("folder") => Taken::Folder,
            Some("file") => Taken::File,
            _ => Taken::Nothing,
        };
        Some(Self { folder: text(&root, "folder")?, taken, makes: all(&root, "makes"), writes: holds(body, &root, "writes"), inside: root.get("inside").map(|inside| words(inside, "name")).unwrap_or_default(), empty: holds(body, &root, "empty"), adds: root.get("adds").and_then(|adds| Some((text(adds, "root")?, text(adds, "name")?))) })
    }
}

/// What another computer would not get of a project: `projects left`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Left {
    pub commits: usize,
    pub changed: usize,
    /// The files with secrets in them that Git does not have, by their way
    /// from the project's folder, and their size.
    pub private: Vec<(String, u64)>,
}

impl Left {
    pub fn read(body: &str) -> Option<Self> {
        let root = read(body)?;
        let count = |key: &str| root.get(key).and_then(|n| number(body, n)).unwrap_or(0) as usize;
        let private = array(&root, "private").unwrap_or_default().iter().filter_map(|v| Some((text(v, "path").filter(|path| !path.is_empty())?, long(body, v, "size")))).collect();
        Some(Self { commits: count("commits"), changed: count("changed"), private })
    }

    /// "2 commits, 5 changed files and .env", and whether that is more than
    /// one thing. None where all of it is on its server.
    pub fn says(&self) -> Option<(String, bool)> {
        let counted = |n: usize, one: &str, more: &str| (n > 0).then(|| if n == 1 { format!("1 {one}") } else { format!("{n} {more}") });
        let private = match self.private.as_slice() {
            [] => None,
            [(path, _)] => Some(path.clone()),
            more => Some(format!("{} private files", more.len())),
        };
        let parts: Vec<String> = [counted(self.commits, "commit", "commits"), counted(self.changed, "changed file", "changed files"), private].into_iter().flatten().collect();
        let many = parts.len() > 1 || self.commits > 1 || self.changed > 1 || self.private.len() > 1;
        let (last, before) = parts.split_last()?;
        Some((if before.is_empty() { last.clone() } else { format!("{} and {last}", before.join(", ")) }, many))
    }
}

/// How far a clone is: `projects coming ID`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub state: String,
    pub percent: Option<u8>,
    /// The server nothing comes from at the moment.
    pub waits: String,
    pub why: String,
    pub detail: String,
    /// The order it was begun with, as it was sent, and all that was written
    /// for it since, in order.
    pub order: String,
    pub said: Vec<String>,
    /// The key of that order, and the files of what was written that lie on
    /// its computer, by their names and where they are there.
    pub key: String,
    pub attached: Vec<(String, String)>,
    /// Its chat, by which each screen keeps what stands in its field, and what
    /// its computer has of that.
    pub chat: String,
    pub draft: String,
}

impl Progress {
    pub fn read(body: &str) -> Option<Self> {
        let root = read(body)?;
        let lines = |key: &str| root.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
        let said = array(&root, "said").unwrap_or_default().iter().filter_map(Value::as_str).map(str::to_owned).collect();
        Some(Self {
            state: words(&root, "state"),
            percent: root.get("percent").and_then(|n| number(body, n)).map(|n| n.min(100) as u8),
            waits: words(&root, "waits"),
            why: words(&root, "why"),
            detail: lines("detail"),
            order: root.get("order").map(|order| body[order.start..order.end].to_owned()).unwrap_or_default(),
            said,
            key: words(&root, "key"),
            chat: words(&root, "chat"),
            draft: root.get("draft").map(|draft| body[draft.start..draft.end].to_owned()).unwrap_or_default(),
            attached: array(&root, "attached").unwrap_or_default().iter().filter_map(|file| Some((text(file, "name").unwrap_or_default(), text(file, "path")?))).collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_computer_tells_its_places_and_one_without_gh_says_nothing_of_an_account() {
        let body = r#"{"version":1,"home":"/Users/ada","usual":"/Users/ada/Developer","usualThere":true,"last":["/Users/ada/work"],"general":["/Users/ada/Developer","/Users/ada/Downloads"],"git":true,"gitInstall":"xcode-select --install","github":"",
            "folders":[{"folder":"/Users/ada/Developer/gum","origin":"github.com/ada/gum","remotes":["github.com/charm/gum"],"git":true,"agents":["claude"],"last":1735300000},{"folder":"/Users/ada/Developer/notes","git":false}]}"#;
        let told = Places::read(body).unwrap();
        assert_eq!((told.home.as_str(), told.usual.as_str(), told.usual_there, told.git), ("/Users/ada", "/Users/ada/Developer", true, true));
        assert_eq!((told.last.len(), told.general.len(), told.install.as_str(), told.github.as_deref()), (1, 2, "xcode-select --install", Some("")));
        assert_eq!(told.folders[0], Found { folder: "/Users/ada/Developer/gum".into(), origin: "github.com/ada/gum".into(), remotes: vec!["github.com/charm/gum".into()], git: true, agents: vec!["claude".into()], last: 1_735_300_000 });
        assert_eq!(told.folders[1], Found { folder: "/Users/ada/Developer/notes".into(), ..Found::default() });
        assert_eq!(Places::read(r#"{"version":1,"home":"/h","usual":"/h/Developer"}"#).unwrap().github, None);
        assert_eq!(Places::read(r#"{"version":2,"home":"/h","usual":"/h/Developer"}"#), None);
    }

    #[test]
    fn a_repository_that_is_refused_or_missing_is_one_that_cannot_be_read_and_a_silent_one_is_not() {
        let look = |state: &str| Look::read(&format!(r#"{{"version":1,"state":"{state}","why":"","origin":"github.com/ada/gum","default":"main","folder":"/h/gum","signIn":"github"}}"#)).unwrap();
        assert_eq!(["open", "refused", "missing", "silent", "empty", "nogit", "later"].map(|state| look(state).reach), [Reach::Open, Reach::Refused, Reach::Refused, Reach::Silent, Reach::Empty, Reach::NoGit, Reach::Silent]);
        assert_eq!((look("open").sign_in, look("open").default.as_str(), look("open").branch.as_str()), (SignIn::GitHub, "main", ""));
        let pull = Look::read(r#"{"version":1,"state":"open","branch":"old","pull":{"number":812,"title":"Fix","branch":"fix/login","from":"someone/gum"},"folder":"/h/ada/gum","byOwner":true}"#).unwrap();
        assert_eq!((pull.branch.as_str(), pull.by_owner), ("fix/login", true));
    }

    #[test]
    fn what_stays_behind_is_counted_and_a_single_private_file_goes_by_its_name() {
        let left = |commits, changed, private: &[&str]| Left { commits, changed, private: private.iter().map(|path| ((*path).to_owned(), 1)).collect() }.says();
        assert_eq!(left(2, 5, &[".env"]), Some(("2 commits, 5 changed files and .env".into(), true)));
        assert_eq!(left(0, 0, &[".env"]), Some((".env".into(), false)));
        assert_eq!(left(1, 0, &[]), Some(("1 commit".into(), false)));
        assert_eq!(left(0, 1, &[".env", "a.pem"]), Some(("1 changed file and 2 private files".into(), true)));
        assert_eq!(left(0, 0, &[]), None);
        assert_eq!(Left::read(r#"{"version":1,"commits":2,"changed":0,"private":[{"path":".env","size":812},{"path":""}]}"#), Some(Left { commits: 2, changed: 0, private: vec![(".env".into(), 812)] }));
    }

    #[test]
    fn a_folder_and_a_clone_on_its_way_are_told_with_all_that_was_written_for_it() {
        let check = Check::read(r#"{"version":1,"folder":"/h/Developer/sera","taken":"","makes":["/h/Developer"],"writes":true,"inside":{"root":"/h","name":"acme"},"empty":false}"#).unwrap();
        assert_eq!((check.taken, check.makes.len(), check.writes, check.inside.as_str()), (Taken::Nothing, 1, true, "acme"));
        assert_eq!(Check::read(r#"{"version":1,"folder":"/h/a","taken":"file","writes":false}"#).unwrap().taken, Taken::File);
        let on = Progress::read(r#"{"version":1,"state":"cloning","percent":43,"waits":"","order":{"kind":"clone","folder":"/h/gum"},"said":["One\ntwo","Three"],"chat":"c0ffee","draft":{"text":"Not sent","at":5}}"#).unwrap();
        assert_eq!((on.percent, on.order.as_str(), on.said.len()), (Some(43), r#"{"kind":"clone","folder":"/h/gum"}"#, 2));
        assert_eq!((on.chat.as_str(), on.draft.as_str()), ("c0ffee", r#"{"text":"Not sent","at":5}"#));
        assert_eq!(Progress::read(r#"{"version":1,"state":"failed","why":"github.com did not answer.","detail":"a\nb"}"#).unwrap().detail, "a\nb");
    }
}

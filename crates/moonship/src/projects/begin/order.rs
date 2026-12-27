//! What a person orders of `begin`, as a window or a phone writes it: read
//! once and looked at whole, before anything of it is made.
use super::super::places;
use crate::chat::js::J;
use crate::models::Choice;

/// So long an order may be: a long task goes with it.
pub const MOST: usize = 64 << 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A folder of its own, with Git and nothing in it.
    New,
    /// A repository brought from a server.
    Clone,
    /// A folder that is there.
    Add,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    pub kind: Kind,
    /// The project's folder, whole: this one and no other.
    pub folder: String,
    /// What a new project is called where its folder is spelled otherwise.
    pub title: String,
    pub address: String,
    /// What a clone is about, where its address named a branch or a pull
    /// request.
    pub branch: String,
    pub pull: Option<u64>,
    /// The start goes into a new branch, not into the project's folder: that
    /// of a pull request always does.
    pub apart: bool,
    pub from: Option<Behind>,
    /// None where it is only made, brought or added.
    pub start: Option<Start>,
}

/// The computer that has the project already, and what stayed behind there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Behind {
    pub computer: String,
    pub root: String,
    pub private: Vec<(String, u64)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Start {
    /// As `--agent` of `projects share` has it: empty for a Terminal alone.
    pub agent: String,
    pub words: String,
    pub choice: Choice,
    /// What the person called it.
    pub name: String,
    /// Files that are on this computer.
    pub files: Vec<String>,
    /// Files on their way to it.
    pub awaits: Vec<Awaited>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Awaited {
    pub name: String,
    /// The computer or the phone it comes from.
    pub from: String,
}

/// So many files are told that stayed behind.
const BEHIND: usize = 100;
/// So many go with a start, those on their way with them: as with a message.
const FILES: usize = crate::uploads::MOST;

impl Order {
    pub fn parse(text: &str) -> Result<Order, String> {
        let wrong = || "That start does not read. Update Moonship on the computer or phone it comes from.".to_owned();
        let told = J::parse(text).filter(|told| matches!(told, J::Obj(_))).ok_or_else(wrong)?;
        let line = |key: &str| told.str(key).unwrap_or_default().trim().to_owned();
        let kind = match told.str("kind").unwrap_or_default() {
            "new" => Kind::New,
            "clone" => Kind::Clone,
            "add" => Kind::Add,
            // Of a Moonship that is newer than this one.
            _ => return Err(super::super::UNKNOWN.into()),
        };
        let folder = places::named(told.str("folder").unwrap_or_default())?;
        let folder = folder.to_str().filter(|folder| *folder != "/").ok_or_else(wrong)?.to_owned();
        let called = || folder.rsplit('/').next().unwrap_or_default().to_owned();
        let title = Some(line("title")).filter(|title| kind == Kind::New && !title.is_empty()).unwrap_or_else(called);
        if kind == Kind::New && !super::super::valid_title(&title) {
            return Err("Name the project, on one line.".into());
        }
        let address = line("address");
        if kind == Kind::Clone && address.is_empty() {
            return Err("Paste a repository’s address, or type owner/name.".into());
        }
        let branch = line("branch");
        // One that is on a server already may be longer than Moonship names.
        if !branch.is_empty() && (branch.len() > 240 || super::super::settings::branch_ok(&format!("{branch}/{{name}}")).is_err()) {
            return Err(format!("{branch:?} is no branch’s name."));
        }
        let pull = told.num("pull").filter(|number| kind == Kind::Clone && *number >= 1. && *number < 1e9).map(|number| number as u64);
        let from = told.get("from").filter(|from| matches!(from, J::Obj(_))).map(|from| Behind {
            computer: from.str("computer").unwrap_or_default().trim().to_owned(),
            root: from.str("root").unwrap_or_default().to_owned(),
            private: from
                .arr("private")
                .iter()
                .filter_map(|one| Some((one.str("path").filter(|path| super::super::settings::shared_path(path).is_ok())?.to_owned(), one.num("size").unwrap_or(0.).max(0.) as u64)))
                .take(BEHIND)
                .collect(),
        });
        let start = match told.get("start") {
            None | Some(J::Null) => None,
            Some(start) => Some(Start::read(start)?),
        };
        Ok(Order { kind, folder, title, address, branch, pull, apart: told.str("place") == Some("branch") || pull.is_some(), from: from.filter(|from| !from.private.is_empty()), start })
    }
}

impl Start {
    fn read(told: &J) -> Result<Start, String> {
        let line = |key: &str| told.str(key).unwrap_or_default().trim().to_owned();
        let choice = Choice { model: line("model"), effort: line("effort"), none: told.flag("default"), ..Choice::default() };
        let start = Start {
            agent: line("agent"),
            words: told.str("words").unwrap_or_default().to_owned(),
            choice,
            name: line("name"),
            files: told.arr("files").iter().filter_map(|file| match file {
                J::Str(path) => Some(path.clone()),
                _ => None,
            }).collect(),
            awaits: told.arr("awaits").iter().map(|one| Awaited { name: one.str("name").unwrap_or_default().trim().to_owned(), from: one.str("from").unwrap_or_default().trim().to_owned() }).filter(|one| !one.name.is_empty()).collect(),
        };
        if start.agent.is_empty() && start.says() {
            return Err("A Terminal without an agent takes no words. Choose an agent for them.".into());
        }
        if start.files.len() + start.awaits.len() > FILES {
            return Err(format!("Up to {FILES} files go with a start."));
        }
        if let Some(file) = start.files.iter().find(|file| !std::path::Path::new(file).is_absolute()) {
            return Err(format!("{file:?} is no file of this computer."));
        }
        if !start.name.is_empty() && !super::super::valid_title(&start.name) {
            return Err("Enter a workspace name on one line, up to 512 bytes.".into());
        }
        Ok(start)
    }

    /// As an order has it, for one that this computer writes itself.
    pub fn told(&self) -> J {
        let start = J::obj().with("agent", self.agent.as_str()).with("words", self.words.as_str());
        start.with("model", self.choice.model.as_str()).with("effort", self.choice.effort.as_str()).with("default", self.choice.none)
    }

    /// Whether anything is to be said to the agent.
    pub fn says(&self) -> bool {
        !self.words.trim().is_empty() || !self.files.is_empty() || !self.awaits.is_empty()
    }

    /// Whether it goes on in a chat, and not in the agent's own program.
    pub fn chats(&self) -> bool {
        self.agent.starts_with("chat:")
    }

    /// As `projects share` and `create` take it, with `task` as the first
    /// words: checked by them, too.
    pub fn options<'a>(&'a self, task: Option<&'a str>) -> Vec<&'a str> {
        let mut options = Vec::new();
        if self.agent.is_empty() {
            return options;
        }
        options.extend(["--agent", &self.agent]);
        if let Some(task) = task {
            options.extend(["--task", task]);
        }
        if self.choice.none || !self.choice.model.is_empty() {
            options.extend(["--model", &self.choice.model]);
        }
        if !self.choice.effort.is_empty() {
            options.extend(["--effort", &self.choice.effort]);
        }
        options
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_order_is_read_whole_or_refused_with_why() {
        let whole = r#"{"kind":"clone","folder":"/work/gum/","address":" charmbracelet/gum ","branch":"fix/login","pull":812,"place":"branch",
            "from":{"computer":"This Mac","root":"/w/gum","private":[{"path":".env","size":812},{"path":"../.env","size":1},{"path":"/etc/x"}]},
            "start":{"agent":"chat:claude@work","words":"Fix it\n","model":"fable","effort":"high","name":"Login","files":["/tmp/a.png"],"awaits":[{"name":"photo.jpg","from":"iPhone"},{"from":"x"}]}}"#;
        let order = Order::parse(whole).unwrap();
        assert_eq!((order.kind, order.folder.as_str(), order.title.as_str(), order.address.as_str()), (Kind::Clone, "/work/gum", "gum", "charmbracelet/gum"));
        assert_eq!((order.branch.as_str(), order.pull, order.apart), ("fix/login", Some(812), true));
        // A path out of the project is none of its files.
        assert_eq!(order.from.unwrap().private, [(".env".to_owned(), 812)]);
        let start = order.start.unwrap();
        assert_eq!((start.words.as_str(), start.awaits.len(), start.chats()), ("Fix it\n", 1, true));
        assert_eq!(start.options(Some("Fix it\n")), ["--agent", "chat:claude@work", "--task", "Fix it\n", "--model", "fable", "--effort", "high"]);
        let new = Order::parse(r#"{"kind":"new","folder":"/work/hava-durumu","title":"Hava Durumu"}"#).unwrap();
        assert!(new.title == "Hava Durumu" && new.start.is_none() && !new.apart && new.from.is_none());
        // No model on purpose is the agent's own choice.
        let bare = Order::parse(r#"{"kind":"add","folder":"/work/orbit","start":{"agent":"claude","default":true}}"#).unwrap();
        assert_eq!(bare.start.unwrap().options(None), ["--agent", "claude", "--model", ""]);
        for (text, why) in [
            ("", "does not read"),
            ("[]", "does not read"),
            (r#"{"kind":"turn","folder":"/w/a"}"#, crate::projects::UNKNOWN),
            (r#"{"kind":"new","folder":"w/a"}"#, "from / or from ~"),
            (r#"{"kind":"new","folder":"/w/../a"}"#, "from / or from ~"),
            (r#"{"kind":"new","folder":"/"}"#, "does not read"),
            (r#"{"kind":"new","folder":"/w/a","title":"a\nb"}"#, "on one line"),
            (r#"{"kind":"clone","folder":"/w/a"}"#, "address"),
            (r#"{"kind":"clone","folder":"/w/a","address":"a/b","branch":"-x"}"#, "branch"),
            (r#"{"kind":"add","folder":"/w/a","start":{"agent":"","words":"Hello"}}"#, "takes no words"),
            (r#"{"kind":"add","folder":"/w/a","start":{"agent":"claude","files":["a.png"]}}"#, "no file of this computer"),
        ] {
            let said = Order::parse(text).unwrap_err();
            assert!(said.contains(why), "{text}: {said}");
        }
    }
}

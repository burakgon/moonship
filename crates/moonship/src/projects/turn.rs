//! From no project to one (0.50): a conversation that began without a project
//! goes on in one, and the folder a shell stands in becomes one. Here is what
//! whoever asks is told first (`turn-look`), what is asked (`turn`,
//! `turn-undo`), and what every window and phone is told all the time: that an
//! agent made a folder, and that a conversation went and can come back.
use crate::chat::js::J;

/// How a conversation has a folder of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum How {
    /// Its agent works in it now.
    Works,
    /// Its agent made it.
    Made,
}

/// A folder that could become its project as it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Own {
    pub folder: String,
    pub how: How,
    pub git: bool,
    /// How it goes on there: of the one its agent is in it is not touched.
    pub goes: Goes,
}

/// The project a folder is of already: the row of the project's own folder,
/// and the one of the piece of work that has the folder, where that is another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Of {
    pub id: String,
    pub name: String,
    pub work: Option<String>,
}

/// How a conversation goes on in a folder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Goes {
    /// All of it goes along, and its agent begins again there.
    #[default]
    Whole,
    /// Its agent begins again there with a summary of it.
    Summary,
    /// It is there already: its agent is not touched, and nothing ends.
    Stays,
}

impl Goes {
    fn word(self) -> &'static str {
        match self {
            Goes::Whole => "whole",
            Goes::Summary => "summary",
            Goes::Stays => "stays",
        }
    }

    fn read(word: Option<&str>) -> Option<Self> {
        [Goes::Whole, Goes::Summary, Goes::Stays].into_iter().find(|goes| word == Some(goes.word()))
    }
}

/// What stands about a conversation without a project, as a page needs it that
/// has it go on in one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Look {
    /// Why not now, in a few words; empty where it can.
    pub waits: String,
    /// A shell alone, whose folder is all there is.
    pub shell: bool,
    /// The agent's name.
    pub agent: String,
    /// The folder it works in now, empty where that cannot be told.
    pub now: String,
    /// The folders it has of its own, the one to be chosen first the first.
    pub own: Vec<Own>,
    /// The project the first of these is of already.
    pub project: Option<Of>,
    /// The files it made among those of all kinds, which stay there.
    pub loose: Vec<String>,
    /// The commands that end with its agent's program, where that begins
    /// again.
    pub ends: Vec<String>,
    /// How it goes on in a folder that is none of `own`.
    pub goes: Goes,
    /// The words that stand unsent in the program of its Terminal.
    pub prompt: String,
    /// Nobody can see whether any do, and that program ends where it goes on
    /// in another folder.
    pub unseen: bool,
    /// The project it is in already, which it goes on from to another one
    /// (0.53): by its name.
    pub within: Option<String>,
}

impl Look {
    pub fn json(&self) -> J {
        let words = |all: &[String]| J::Arr(all.iter().map(|one| J::Str(one.clone())).collect());
        let own = |own: &Own| J::obj().with("folder", own.folder.as_str()).with("how", if own.how == How::Works { "works" } else { "made" }).with("git", own.git).with("goes", own.goes.word());
        let mut told = J::obj().with("version", 1u64).with("can", self.waits.is_empty()).with("waits", self.waits.as_str());
        told.set("kind", if self.shell { "shell" } else { "talk" });
        told.set("agent", self.agent.as_str());
        told.set("now", self.now.as_str());
        told.set("own", J::Arr(self.own.iter().map(own).collect()));
        if let Some(of) = &self.project {
            let mut project = J::obj().with("id", of.id.as_str()).with("name", of.name.as_str());
            if let Some(work) = &of.work {
                project.set("work", work.as_str());
            }
            told.set("project", project);
        }
        told.set("loose", words(&self.loose));
        told.set("ends", words(&self.ends));
        let told = told.with("goes", self.goes.word()).with("prompt", self.prompt.as_str());
        let told = if self.unseen { told.with("unseen", true) } else { told };
        match &self.within {
            Some(name) => told.with("in", name.as_str()),
            None => told,
        }
    }

    /// The answer of a computer that knows the question.
    pub fn read(text: &str) -> Option<Self> {
        let told = J::parse(text).filter(|told| told.num("version") == Some(1.0) && told.get("can").is_some())?;
        let word = |key: &str| told.str(key).unwrap_or_default().to_owned();
        let words = |key: &str| told.arr(key).iter().filter_map(J::as_str).map(str::to_owned).collect();
        let goes = Goes::read(told.str("goes")).unwrap_or_default();
        let own = |own: &J| {
            let how = if own.str("how") == Some("works") { How::Works } else { How::Made };
            let there = if how == How::Works { Goes::Stays } else { goes };
            Some(Own { folder: own.str("folder").filter(|folder| folder.starts_with('/'))?.to_owned(), how, git: own.flag("git"), goes: Goes::read(own.str("goes")).unwrap_or(there) })
        };
        let waits = word("waits");
        Some(Self {
            waits: if told.flag("can") { String::new() } else if waits.is_empty() { NOT_NOW.to_owned() } else { waits },
            shell: told.str("kind") == Some("shell"),
            agent: word("agent"),
            now: word("now"),
            own: told.arr("own").iter().filter_map(own).collect(),
            project: told.get("project").and_then(|of| Some(Of { id: of.str("id")?.to_owned(), name: of.str("name").unwrap_or_default().to_owned(), work: of.str("work").map(str::to_owned) })),
            loose: words("loose"),
            ends: words("ends"),
            goes,
            prompt: word("prompt"),
            unseen: told.flag("unseen"),
            within: told.str("in").map(str::to_owned),
        })
    }
}

const NOT_NOW: &str = "Not now";

/// Why its agent's program does not end yet where nobody can see whether words
/// stand unsent at its prompt: said once, and whoever asks again knows it.
pub(crate) const UNSEEN: &str = "Moonship cannot see whether something is typed there and not sent. If nothing is, press once more.";

/// Why one that went is not taken back.
pub(crate) const NO_WAY_BACK: &str = "It has gone on there since, so it cannot be taken back.";

/// Where a conversation goes on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum To {
    /// Exactly this folder, which it has of its own, becomes a project.
    Own { folder: String },
    /// A new folder, with Git and nothing else in it.
    New { folder: String, title: String },
    /// A project of this computer, or a piece of work in it.
    Project { id: String, work: Option<String> },
    /// A new branch in one, in a folder of its own.
    Branch { id: String },
}

impl To {
    pub fn text(&self) -> String {
        self.json().text()
    }

    /// The same of a person who was told that nobody can see whether something
    /// stands unsent at the prompt.
    pub fn knowing(&self) -> String {
        self.json().with("knowing", vec![J::from("unseen")]).text()
    }

    /// Whether whoever asks so was told that.
    pub fn knows(text: &str) -> bool {
        J::parse(text).is_some_and(|told| told.arr("knowing").iter().any(|kind| kind.as_str() == Some("unseen")))
    }

    fn json(&self) -> J {
        let told = |to: &str| J::obj().with("to", to);
        match self {
            To::Own { folder } => told("own").with("folder", folder.as_str()),
            To::New { folder, title } => told("new").with("folder", folder.as_str()).with("title", title.as_str()),
            To::Project { id, work: None } => told("project").with("id", id.as_str()),
            To::Project { id, work: Some(work) } => told("project").with("id", id.as_str()).with("work", work.as_str()),
            To::Branch { id } => told("branch").with("id", id.as_str()),
        }
    }

    pub fn read(text: &str) -> Option<Self> {
        let told = J::parse(text)?;
        let folder = || told.str("folder").filter(|folder| !folder.is_empty() && super::valid_label(folder, 4096)).map(str::to_owned);
        let row = |key: &str| told.str(key).filter(|id| super::valid_id(id)).map(str::to_owned);
        Some(match told.str("to")? {
            "own" => To::Own { folder: folder()? },
            "new" => To::New { folder: folder()?, title: told.str("title").unwrap_or_default().trim().to_owned() },
            "project" => To::Project { id: row("id")?, work: if told.get("work").is_some() { Some(row("work")?) } else { None } },
            "branch" => To::Branch { id: row("id")? },
            _ => return None,
        })
    }
}

/// What came of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Turned {
    /// The folder is asked about first, in the conversation, which goes on by
    /// itself after the yes.
    pub asks: bool,
    pub terminal: u32,
    /// The row it is in, or will be: empty while that is not made.
    pub id: String,
    /// The others without a project that work in the very same folder, which
    /// came along.
    pub with: Vec<u32>,
    /// What of the folder that was made for it is not as it should be, in a
    /// sentence or two; empty where all is.
    pub warning: String,
}

impl Turned {
    pub fn text(&self) -> String {
        let with = J::Arr(self.with.iter().map(|terminal| J::from(f64::from(*terminal))).collect());
        let told = J::obj().with("version", 1u64).with("state", if self.asks { "trust" } else { "there" }).with("terminal", f64::from(self.terminal)).with("id", self.id.as_str()).with("with", with);
        if self.warning.is_empty() { told } else { told.with("warning", self.warning.as_str()) }.text()
    }

    pub fn read(text: &str) -> Option<Self> {
        let told = J::parse(text).filter(|told| told.num("version") == Some(1.0))?;
        let asks = match told.str("state")? {
            "there" => false,
            "trust" => true,
            _ => return None,
        };
        Some(Self { asks, terminal: told.num("terminal")? as u32, id: told.str("id").unwrap_or_default().to_owned(), with: told.arr("with").iter().filter_map(J::as_num).map(|terminal| terminal as u32).collect(), warning: told.str("warning").unwrap_or_default().to_owned() })
    }
}

/// A folder an agent made in a conversation without a project, as its turn
/// tells it, and the list for one in a Terminal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Made {
    pub folder: String,
    pub name: String,
}

impl Made {
    pub fn of(folder: &str) -> Self {
        Self { folder: folder.to_owned(), name: folder.rsplit('/').next().unwrap_or(folder).to_owned() }
    }

    pub fn json(&self) -> J {
        J::obj().with("folder", self.folder.as_str()).with("name", self.name.as_str())
    }

    pub fn read(told: &J) -> Option<Self> {
        let folder = told.str("folder").filter(|folder| folder.starts_with('/'))?;
        Some(Self { name: told.str("name").map_or_else(|| Self::of(folder).name, str::to_owned), folder: folder.to_owned() })
    }
}

/// A conversation that goes on in a project since a moment ago, while that can
/// be taken back.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Moved {
    /// Where it works now, and where it did before.
    pub folder: String,
    pub from: String,
    /// The files it made that stayed there.
    pub loose: Vec<String>,
}

impl Moved {
    /// What stayed behind, as a sentence names it.
    pub fn left(&self) -> String {
        match self.loose.as_slice() {
            [] => String::new(),
            [one] => one.clone(),
            [one, two] => format!("{one} and {two}"),
            [one, more @ ..] => format!("{one} and {} other files", more.len()),
        }
    }

    pub fn json(&self) -> J {
        let loose = J::Arr(self.loose.iter().map(|file| J::Str(file.clone())).collect());
        J::obj().with("folder", self.folder.as_str()).with("left", self.left()).with("from", self.from.as_str()).with("loose", loose)
    }

    pub fn read(told: &J) -> Option<Self> {
        let loose = told.arr("loose").iter().filter_map(J::as_str).map(str::to_owned).collect();
        Some(Self { folder: told.str("folder").filter(|folder| folder.starts_with('/'))?.to_owned(), from: told.str("from").unwrap_or_default().to_owned(), loose })
    }
}

/// What the list tells of the conversations in Terminals: those whose agent
/// made a folder, by their Terminal, and those that went and can come back.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Listed {
    pub made: Vec<(u32, Made)>,
    pub moved: Vec<(u32, Moved)>,
}

impl Listed {
    pub fn text(&self) -> String {
        let at = |terminal: u32, told: J| told.with("terminal", f64::from(terminal));
        let made = self.made.iter().map(|(terminal, made)| at(*terminal, made.json())).collect();
        let moved = self.moved.iter().map(|(terminal, moved)| at(*terminal, moved.json())).collect();
        J::obj().with("made", J::Arr(made)).with("moved", J::Arr(moved)).text()
    }

    pub fn read(text: &str) -> Option<Self> {
        fn all<T>(told: &J, key: &str, read: fn(&J) -> Option<T>) -> Vec<(u32, T)> {
            told.arr(key).iter().filter_map(|one| Some((one.num("terminal").filter(|terminal| *terminal >= 1.0)? as u32, read(one)?))).collect()
        }
        let told = J::parse(text)?;
        Some(Self { made: all(&told, "made", Made::read), moved: all(&told, "moved", Moved::read) })
    }

    /// What a row without a project says of its `terminals`, as it goes at the
    /// end of the row.
    pub fn made_flag(&self, terminals: &[u32]) -> String {
        flag("made", terminals, &self.made, Made::json)
    }

    /// And one of a project.
    pub fn moved_flag(&self, terminals: &[u32]) -> String {
        flag("moved", terminals, &self.moved, Moved::json)
    }
}

fn flag<T>(key: &str, terminals: &[u32], all: &[(u32, T)], json: fn(&T) -> J) -> String {
    let its: Vec<J> = all
        .iter()
        .filter(|(terminal, _)| terminals.contains(terminal))
        .map(|(terminal, one)| {
            let mut told = J::obj().with("terminal", f64::from(*terminal));
            for (key, value) in json(one).members() {
                told.set(key, value.clone());
            }
            told
        })
        .collect();
    if its.is_empty() { String::new() } else { format!(r#","{key}":{}"#, J::Arr(its).text()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_reads_what_a_computer_told_of_a_conversation_without_a_project() {
        let told = r#"{"version":1,"can":true,"waits":"","kind":"talk","agent":"Claude Code","now":"/home/dev","own":[{"folder":"/home/dev/orbit","how":"works","git":false,"goes":"stays"},{"folder":"/home/dev/hava-durumu","how":"made","git":true,"goes":"summary"}],"project":{"id":"00000000000000000000000000000007","name":"orbit","work":"00000000000000000000000000000008"},"loose":["rename_photos.py"],"ends":["npm run dev"],"goes":"summary","prompt":"and then"}"#;
        let look = Look::read(told).unwrap();
        assert_eq!(look.json().text(), told);
        assert_eq!((look.own[0].how, look.own[1].how, look.goes, look.shell), (How::Works, How::Made, Goes::Summary, false));
        // Only of a prompt that nobody can see it is said that it is so.
        let unseen = format!("{},\"unseen\":true}}", told.strip_suffix('}').unwrap());
        assert_eq!((look.unseen, Look::read(&unseen).unwrap().unseen), (false, true));
        assert_eq!(Look { unseen: true, ..look }.json().text(), unseen);
        // Where it works its agent is not touched, also where nobody says so.
        let short = Look::read(r#"{"version":1,"can":true,"goes":"summary","own":[{"folder":"/a","how":"works"},{"folder":"/b","how":"made"}]}"#).unwrap();
        assert_eq!((short.own[0].goes, short.own[1].goes), (Goes::Stays, Goes::Summary));
        // One that waits says for what, and never nothing.
        let waits = Look { waits: "Its agent is at work".into(), ..Look::default() }.json();
        assert_eq!((waits.flag("can"), waits.str("waits")), (false, Some("Its agent is at work")));
        assert_eq!(Look::read(r#"{"version":1,"can":false}"#).unwrap().waits, NOT_NOW);
        // What another version tells is no answer to this.
        for other in ["{}", r#"{"version":2,"can":true}"#, "Unknown Projects command.", r#"{"version":1}"#] {
            assert_eq!(Look::read(other), None, "{other}");
        }
    }

    #[test]
    fn where_it_goes_on_is_asked_and_read_in_the_same_words() {
        let id = "0123456789abcdef0123456789abcdef".to_owned();
        for (to, text) in [
            (To::Own { folder: "/home/dev/hava-durumu".into() }, r#"{"to":"own","folder":"/home/dev/hava-durumu"}"#.to_owned()),
            (To::New { folder: "/home/dev/orbit".into(), title: "Yörünge".into() }, r#"{"to":"new","folder":"/home/dev/orbit","title":"Yörünge"}"#.to_owned()),
            (To::Project { id: id.clone(), work: None }, format!(r#"{{"to":"project","id":"{id}"}}"#)),
            (To::Project { id: id.clone(), work: Some(id.clone()) }, format!(r#"{{"to":"project","id":"{id}","work":"{id}"}}"#)),
            (To::Branch { id: id.clone() }, format!(r#"{{"to":"branch","id":"{id}"}}"#)),
        ] {
            // Also of who was told that nobody can see what is typed there.
            let knowing = format!("{},\"knowing\":[\"unseen\"]}}", text.strip_suffix('}').unwrap());
            assert_eq!((to.knowing(), To::read(&knowing)), (knowing.clone(), Some(to.clone())));
            assert_eq!((To::knows(&knowing), To::knows(&text)), (true, false));
            assert_eq!((to.text(), To::read(&text)), (text.clone(), Some(to)));
        }
        // What names no place, or not one this version knows, is not guessed.
        for bad in ["", "{}", r#"{"to":"own"}"#, r#"{"to":"own","folder":""}"#, r#"{"to":"project","id":"7"}"#, &format!(r#"{{"to":"project","id":"{id}","work":"8"}}"#), r#"{"to":"elsewhere","folder":"/home/dev"}"#] {
            assert_eq!(To::read(bad), None, "{bad}");
        }
    }

    #[test]
    fn what_came_of_it_names_the_conversation_and_those_that_came_along() {
        let there = Turned { asks: false, terminal: 7, id: "0123456789abcdef0123456789abcdef".into(), with: vec![8, 9], warning: String::new() };
        assert_eq!(there.text(), r#"{"version":1,"state":"there","terminal":7,"id":"0123456789abcdef0123456789abcdef","with":[8,9]}"#);
        assert_eq!(Turned::read(&there.text()), Some(there));
        let asks = Turned { asks: true, terminal: 7, id: String::new(), with: vec![], warning: "Git is not on this computer.".into() };
        assert_eq!(asks.text(), r#"{"version":1,"state":"trust","terminal":7,"id":"","with":[],"warning":"Git is not on this computer."}"#);
        assert_eq!(Turned::read(&asks.text()), Some(asks));
        assert_eq!(Turned::read(r#"{"version":1,"state":"later","terminal":7}"#), None);
    }

    #[test]
    fn the_list_says_of_each_terminal_what_its_agent_made_and_which_went() {
        let listed = Listed {
            made: vec![(7, Made::of("/home/dev/hava-durumu")), (9, Made::of("/home/dev/notes"))],
            moved: vec![(8, Moved { folder: "/home/dev/orbit".into(), from: "/home/dev".into(), loose: vec!["rename_photos.py".into()] })],
        };
        assert_eq!(Listed::read(&listed.text()).as_ref(), Some(&listed));
        assert_eq!(listed.made_flag(&[7, 8]), r#","made":[{"terminal":7,"folder":"/home/dev/hava-durumu","name":"hava-durumu"}]"#);
        assert_eq!(listed.moved_flag(&[7, 8]), r#","moved":[{"terminal":8,"folder":"/home/dev/orbit","left":"rename_photos.py","from":"/home/dev","loose":["rename_photos.py"]}]"#);
        assert_eq!((listed.made_flag(&[8]), listed.moved_flag(&[])), (String::new(), String::new()));
    }

    #[test]
    fn what_stayed_behind_is_said_in_a_few_words() {
        let left = |files: &[&str]| Moved { loose: files.iter().map(|file| (*file).to_owned()).collect(), ..Moved::default() }.left();
        assert_eq!([left(&[]), left(&["a.py"]), left(&["a.py", "b.py"]), left(&["a.py", "b.py", "c.py", "d.py"])], ["", "a.py", "a.py and b.py", "a.py and 3 other files"].map(str::to_owned));
    }
}

//! What the list of a computer says of starts that make, bring or add a
//! project first, of the projects that are on their way, and of what stands
//! in it without a project: since 0.50. An earlier computer says none of it.
use super::*;

/// More on their way at once than a computer has: what a list says beyond
/// these is not read.
const MOST: usize = 64;

/// Which repository a project's folder is of, as `server/owner/name`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Origin {
    pub origin: String,
    /// The others it knows, as the one a fork was made from.
    pub remotes: Vec<String>,
}

/// How far a project is that is being cloned.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    #[default]
    Cloning,
    /// Its folder is there, and a person has not said yet that they trust it.
    Trust,
    Stopping,
    /// It was stopped, or could not be cloned: what was written for it waits
    /// for the page it began on.
    Failed,
}

/// A project that is on its way: it has its place in the list before its
/// folder is there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Arriving {
    /// The id the project's own folder will have.
    pub id: String,
    /// What its start is asked after by: the one who pressed made it.
    pub key: String,
    pub folder: String,
    pub title: String,
    pub address: String,
    /// The Terminal its first words wait in, where there are any.
    pub terminal: Option<u32>,
    pub stage: Stage,
    pub why: String,
    pub detail: String,
    /// Words wait for it.
    pub words: bool,
    pub since: u64,
}

/// A folder an agent without a project made in a turn.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Made {
    pub folder: String,
    pub name: String,
}

/// Where a conversation in a Terminal goes on since it became a project's:
/// while that can still be taken back.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Moved {
    pub folder: String,
    /// The files that stayed where it was before.
    pub left: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offers {
    /// It makes, clones and adds a project together with its first start.
    pub begins: bool,
    /// It takes a conversation without a project into one.
    pub turns: bool,
    /// And one of a project into another one (0.53).
    pub moves: bool,
    origins: HashMap<String, Origin>,
    pub arriving: Vec<Arriving>,
    /// Of what has no project, by its id: those in a folder of the person's
    /// own that never becomes a project, as the home folder; and those with a
    /// conversation, which come back after a restart.
    general: HashSet<String>,
    kept: HashSet<String>,
    made: HashMap<u32, Vec<Made>>,
    moved: HashMap<u32, Moved>,
}

fn holds(body: &str, value: &Value, key: &str) -> bool {
    value.get(key).is_some_and(|flag| matches!(flag.kind, Kind::Bool) && &body[flag.start..flag.end] == "true")
}

fn long(body: &str, value: &Value, key: &str) -> u64 {
    value.get(key).filter(|n| matches!(n.kind, Kind::Number)).and_then(|n| body[n.start..n.end].parse().ok()).unwrap_or(0)
}

fn terminal(body: &str, value: &Value) -> Option<u32> {
    number(body, value.get("terminal")?).filter(|&id| id > 0)
}

impl Arriving {
    fn read(body: &str, v: &Value) -> Option<Self> {
        let words = |key: &str| text(v, key).unwrap_or_default();
        let (id, folder) = (words("id"), words("folder"));
        let stage = match v.get("state")?.as_str()? {
            "cloning" => Stage::Cloning,
            "trust" => Stage::Trust,
            "stopping" => Stage::Stopping,
            "failed" => Stage::Failed,
            _ => return None,
        };
        let title = Some(words("title")).filter(|title| !title.is_empty()).or_else(|| folder.rsplit('/').next().map(str::to_owned)).unwrap_or_default();
        // What a server said may have lines of its own.
        let detail = v.get("detail").and_then(Value::as_str).unwrap_or_default().to_owned();
        (!id.is_empty() && !folder.is_empty()).then(|| Self { id, key: words("key"), folder, title, address: words("address"), terminal: terminal(body, v), stage, why: words("why"), detail, words: holds(body, v, "words"), since: long(body, v, "since") })
    }
}

impl Offers {
    pub(super) fn read(body: &str, root: &Value) -> Self {
        let knows = |key: &str| root.get(key).and_then(|n| number(body, n)).is_some_and(|n| n > 0);
        let mut told = Self { begins: knows("begin"), turns: knows("turns"), moves: root.get("turns").and_then(|n| number(body, n)).is_some_and(|n| n > 1), ..Self::default() };
        for v in array(root, "workspaces").unwrap_or_default() {
            if let (Some(root), Some(origin)) = (text(v, "root"), text(v, "origin").filter(|origin| !origin.is_empty())) {
                let remotes = array(v, "remotes").unwrap_or_default().iter().filter_map(Value::as_str).map(str::to_owned).collect();
                told.origins.insert(root, Origin { origin, remotes });
            }
            for v in array(v, "moved").unwrap_or_default() {
                if let (Some(id), Some(folder)) = (terminal(body, v), text(v, "folder")) {
                    told.moved.insert(id, Moved { folder, left: text(v, "left").unwrap_or_default() });
                }
            }
        }
        for v in array(root, "temps").unwrap_or_default().iter().take(MAX_TEMPS) {
            let Some(id) = text(v, "id") else { continue };
            for v in array(v, "made").unwrap_or_default() {
                if let (Some(id), Some(folder), Some(name)) = (terminal(body, v), text(v, "folder"), text(v, "name")) {
                    told.made.entry(id).or_default().push(Made { folder, name });
                }
            }
            if holds(body, v, "general") {
                told.general.insert(id.clone());
            }
            if holds(body, v, "saved") {
                told.kept.insert(id);
            }
        }
        told.arriving = array(root, "coming").unwrap_or_default().iter().take(MOST).filter_map(|v| Arriving::read(body, v)).collect();
        told
    }

    /// The repository of the project at `root`, where it has one.
    pub fn origin(&self, root: &str) -> Option<&Origin> {
        self.origins.get(root)
    }

    /// The project with this id that is on its way.
    pub fn arrives(&self, id: &str) -> Option<&Arriving> {
        self.arriving.iter().find(|one| one.id == id)
    }

    /// Whether what stands without a project under this id is in a folder that
    /// never becomes one.
    pub fn general(&self, id: &str) -> bool {
        self.general.contains(id)
    }

    /// Whether it has a conversation, and comes back after a restart.
    pub fn kept(&self, id: &str) -> bool {
        self.kept.contains(id)
    }

    /// The folders the agent in Terminal `id` made without a project, the
    /// newest last.
    pub fn made(&self, id: u32) -> &[Made] {
        self.made.get(&id).map_or(&[], Vec::as_slice)
    }

    pub fn moved(&self, id: u32) -> Option<&Moved> {
        self.moved.get(&id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_computer_tells_what_is_on_its_way_and_what_stands_without_a_project_and_one_of_before_tells_nothing() {
        let body = r#"{"version":1,"begin":1,"turns":1,"agents":[],"tempProjects":true,
            "workspaces":[{"id":"a","project":"orbit","root":"/code/orbit","name":"orbit","folder":"/code/orbit","branch":"main","terminals":[1],"origin":"github.com/ada/orbit","remotes":["github.com/acme/orbit"],"moved":[{"terminal":1,"folder":"/code/orbit","left":"rename.py"}]},
                          {"id":"b","project":"notes","root":"/code/notes","name":"notes","folder":"/code/notes","branch":"","terminals":[]}],
            "temps":[{"id":"t1","project":"ada","root":"/home/ada","name":"ada","folder":"/home/ada","branch":"","terminals":[7],"temp":true,"general":true,"saved":true,"made":[{"terminal":7,"folder":"/home/ada/one","name":"one"},{"terminal":7,"folder":"/home/ada/two","name":"two"}]},
                     {"id":"t2","project":"tools","root":"/opt/tools","name":"tools","folder":"/opt/tools","branch":"","terminals":[8],"temp":true}],
            "coming":[{"id":"c1","key":"k1","folder":"/code/gum","title":"gum","address":"github.com/charm/gum","terminal":9,"state":"cloning","words":true,"since":12},
                      {"id":"c2","key":"k2","folder":"/code/app","address":"host.example/team/app","state":"failed","why":"host.example did not answer.","detail":"fatal: one\ntwo"},
                      {"id":"c3","folder":"/code/odd","state":"dancing"},{"id":"","folder":"/code/x","state":"trust"}]}"#;
        let told = decode(body).unwrap().offers;
        assert!(told.begins && told.turns);
        assert_eq!(told.origin("/code/orbit"), Some(&Origin { origin: "github.com/ada/orbit".into(), remotes: vec!["github.com/acme/orbit".into()] }));
        assert_eq!(told.origin("/code/notes"), None);
        assert_eq!((told.general("t1"), told.kept("t1"), told.general("t2"), told.kept("t2")), (true, true, false, false));
        assert_eq!(told.made(7).iter().map(|made| made.name.as_str()).collect::<Vec<_>>(), ["one", "two"]);
        assert!(told.made(8).is_empty());
        assert_eq!(told.moved(1), Some(&Moved { folder: "/code/orbit".into(), left: "rename.py".into() }));
        // What cannot be read of what is on its way is left out, and the rest stands.
        let stages: Vec<_> = told.arriving.iter().map(|one| (one.id.as_str(), one.title.as_str(), one.stage, one.terminal)).collect();
        assert_eq!(stages, [("c1", "gum", Stage::Cloning, Some(9)), ("c2", "app", Stage::Failed, None)]);
        assert_eq!((told.arriving[0].words, told.arriving[1].words, told.arriving[1].detail.as_str()), (true, false, "fatal: one\ntwo"));
        assert_eq!(told.arrives("c1").map(|one| one.since), Some(12));
        assert_eq!(told.arrives("c3"), None);
        // One of before says none of it.
        let before = decode(r#"{"version":1,"agents":[],"workspaces":[{"id":"a","project":"orbit","root":"/o","name":"orbit","folder":"/o","branch":"main","terminals":[]}]}"#).unwrap().offers;
        assert_eq!(before, Offers::default());
    }

    #[test]
    fn a_project_whose_folder_is_gone_is_told_by_either_word() {
        let row = |more: &str| format!(r#"{{"version":1,"agents":[],"workspaces":[{{"id":"a","project":"orbit","root":"/o","name":"orbit","folder":"/o","branch":"","terminals":[]{more}}}]}}"#);
        for (more, gone) in [("", false), (r#","missing":true"#, true), (r#","gone":true"#, true), (r#","gone":false"#, false)] {
            assert_eq!(decode(&row(more)).unwrap().missing.contains("/o"), gone, "{more}");
        }
    }
}

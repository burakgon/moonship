//! The order a person gives a computer's list, and the groups they put its
//! projects in. The computer keeps both. What is changed here shows at once,
//! by the rules it is kept by there, and is asked of the computer one change
//! after the other: what it answers to the last is the list as it is.
use super::*;
use crate::projects::order::{Order, Told};
use crate::projects::settings::COLORS;
use std::collections::VecDeque;

/// Some projects of one computer under a name of their own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectGroup {
    pub id: String,
    pub name: String,
    /// One of the Sidebar's hues, or none.
    pub hue: Option<usize>,
    /// Its projects by their folders, in the order of the list.
    pub projects: Vec<String>,
}

impl ProjectGroup {
    /// The groups a list tells, of the projects it has: each in one at most.
    pub(super) fn all(root: &Value, workspaces: &[Workspace]) -> Vec<Self> {
        let mut free: HashSet<&str> = workspaces.iter().map(|ws| ws.root.as_str()).collect();
        let mut ids = HashSet::new();
        let group = |v: &Value| {
            let (id, name) = (text(v, "id")?, text(v, "name")?);
            let hue = text(v, "color").and_then(|color| COLORS.iter().position(|known| *known == color));
            let projects: Vec<_> = array(v, "projects")?.iter().filter_map(Value::as_str).filter(|root| free.remove::<str>(root)).map(str::to_owned).collect();
            (!id.is_empty() && !projects.is_empty() && ids.insert(id.clone())).then_some(Self { id, name, hue, projects })
        };
        array(root, "groups").unwrap_or_default().iter().filter_map(group).collect()
    }

    fn told(&self) -> Told {
        let color = self.hue.and_then(|hue| COLORS.get(hue)).copied().unwrap_or_default();
        Told { id: self.id.clone(), name: self.name.clone(), color: color.to_owned(), projects: self.projects.clone() }
    }

    fn of(told: Told) -> Self {
        let Told { id, name, color, projects } = told;
        Self { id, name, hue: COLORS.iter().position(|known| *known == color), projects }
    }
}

/// The id of a new group whose name is still being written: its computer has
/// none of it yet.
pub const NAMING: &str = "\u{1}";

/// The order of a list of saved workspaces and their groups.
fn order_of<'a>(saved: impl Iterator<Item = &'a Workspace>, groups: &[ProjectGroup]) -> Order {
    Order::of_list(saved.map(|ws| (ws.id.as_str(), ws.root.as_str())), groups.iter().map(ProjectGroup::told))
}

/// One change, in the words of the command that makes it.
struct Change {
    words: Vec<String>,
    /// The id a group it makes goes by here until the computer names it.
    made: Option<String>,
}

/// What a person changed here and the computer has not answered yet.
#[derive(Default)]
pub(super) struct Changes {
    waiting: VecDeque<Change>,
    asked: Option<(Change, mpsc::Receiver<Result<Directory, String>>)>,
    /// The order the computer told last: what is shown again where it does
    /// not make a change.
    kept: Option<Order>,
    /// The id the computer gave each group made here, by the one it went by
    /// until then: a field for its name, or a menu, may still have that.
    given: HashMap<String, String>,
    made: usize,
    /// The project whose new group is being named, and the order without
    /// that group.
    naming: Option<(String, Order)>,
    /// Why the computer did not make a change: said once.
    refused: Option<String>,
}

/// What is said of a computer that is not there to change its list.
pub fn not_there(computer: &str) -> String {
    match computer {
        "local" => "This computer is not connected. Nothing was moved.".into(),
        name => format!("{name} is not connected. Nothing was moved."),
    }
}

/// And of one whose Moonship cannot.
pub fn older_there(computer: &str) -> String {
    match computer {
        "local" => "Update Moonship on this computer to arrange its projects.".into(),
        name => format!("Update Moonship on {name} to arrange its projects."),
    }
}

/// Asks a computer for one change, and reads the list it answers with.
fn ask(computer: &Connection, words: &[&str]) -> Result<Directory, String> {
    if computer.stale() || computer.retired() {
        return Err(not_there(computer.name()));
    }
    let stream = computer.stream(false).map_err(|_| not_there(computer.name()))?;
    let body = crate::projects::run(stream, computer.remote(), words).map_err(|why| if why == crate::projects::UNKNOWN { older_there(computer.name()) } else { why })?;
    decode(&body).ok_or_else(|| older_there(computer.name()))
}

impl Projects {
    fn order(&self) -> Order {
        order_of(self.saved(), &self.groups)
    }

    /// Each project by the workspace of it that was added first, in the
    /// order they were added: what goes by it, as a project's colour, stays
    /// as it is when a project is moved.
    pub fn firsts(&self) -> Vec<&Workspace> {
        let mut firsts: Vec<_> = self.saved().collect();
        firsts.sort_by_key(|ws| ws.added);
        let mut seen = HashSet::new();
        firsts.retain(|ws| seen.insert(ws.root.as_str()));
        firsts
    }

    /// A group by its id, also by the one it went by before the computer
    /// gave it its own.
    pub fn group(&self, id: &str) -> Option<&ProjectGroup> {
        let find = |id: &str| self.groups.iter().find(|group| group.id == id);
        find(id).or_else(|| find(self.changes.given.get(id)?))
    }

    /// The group a project is in.
    pub fn group_of(&self, root: &str) -> Option<&ProjectGroup> {
        self.groups.iter().find(|group| group.projects.iter().any(|project| project == root))
    }

    /// What a group is called until a person names it.
    pub fn free_name(&self) -> String {
        self.order().free_name()
    }

    /// The order after a change in the words of its command, with the id of
    /// a group it makes; or why there is none.
    fn after(&self, words: &[&str], made: &str) -> Result<Order, String> {
        let mut order = self.order();
        order.change(words, made).ok_or(crate::projects::UNKNOWN)??;
        Ok(order)
    }

    /// Whether a change moves anything.
    pub fn moves(&self, words: &[&str]) -> bool {
        self.after(words, "").is_ok_and(|order| order != self.order())
    }

    /// Changes the list in the words of the computer's own command: here at
    /// once, and there as soon as what was changed before it is answered.
    /// Of a group it makes, the id it goes by; or why it cannot be done,
    /// and then nothing is.
    pub fn arrange(&mut self, words: &[&str]) -> Result<Option<String>, String> {
        let words: Vec<String> = words.iter().map(|word| self.group(word).map_or(*word, |group| &group.id).to_owned()).collect();
        let said: Vec<&str> = words.iter().map(String::as_str).collect();
        // No name has such a character, and no id a computer gives.
        let made = matches!(said[..], ["groups", "new", ..]).then(|| format!("\u{1}{}", self.changes.made + 1));
        let before = self.order();
        let after = self.after(&said, made.as_deref().unwrap_or_default())?;
        if after == before {
            return Ok(None);
        }
        self.changes.made += usize::from(made.is_some());
        self.changes.kept.get_or_insert(before);
        self.changes.waiting.push_back(Change { words, made: made.clone() });
        self.show_order(&after);
        Ok(made)
    }

    /// Shows a new group of a project, for a person to give it its name.
    pub fn begin_group(&mut self, root: &str) -> Result<(), String> {
        let _ = self.end_group(None);
        let before = self.order();
        let after = self.after(&["groups", "new", &before.free_name(), root], NAMING)?;
        self.show_order(&after);
        self.changes.naming = Some((root.to_owned(), before));
        Ok(())
    }

    /// The group that is being named gets this name, and its computer is
    /// asked for it: or why it cannot be called so, and it is still being
    /// named. Without a name it goes, and nothing was changed.
    pub fn end_group(&mut self, name: Option<&str>) -> Result<(), String> {
        let Some((root, before)) = self.changes.naming.take() else { return Ok(()) };
        let shown = self.order();
        self.show_order(&before);
        let Some(Err(why)) = name.map(|name| self.arrange(&["groups", "new", name, &root])) else { return Ok(()) };
        self.show_order(&shown);
        self.changes.naming = Some((root, before));
        Err(why)
    }

    /// The list was told anew: the group that is being named stands there
    /// too, as long as its project does.
    pub(super) fn name_on(&mut self) {
        if let Some((root, _)) = self.changes.naming.take() {
            let _ = self.begin_group(&root);
        }
    }

    /// Whether a change made here is not answered yet.
    pub(super) fn changing(&self) -> bool {
        self.changes.asked.is_some() || !self.changes.waiting.is_empty()
    }

    /// Why the computer did not make a change: once.
    pub fn refusal(&mut self) -> Option<String> {
        self.changes.refused.take()
    }

    /// The list stands in this order from now on.
    fn show_order(&mut self, order: &Order) {
        let at: HashMap<&str, usize> = order.rows().enumerate().map(|(at, (id, _))| (id, at)).collect();
        // The temp projects stay after all that is saved.
        self.workspaces.sort_by_key(|ws| (ws.temp, at.get(ws.id.as_str()).copied().unwrap_or(usize::MAX)));
        self.groups = order.told().into_iter().map(ProjectGroup::of).collect();
        self.by_terminal = self.workspaces.iter().enumerate().flat_map(|(i, ws)| ws.terminals.iter().map(move |&id| (id, i))).collect();
        self.generation = self.generation.wrapping_add(1);
    }

    /// The next change to ask for, in the words the computer knows, where
    /// none is under way.
    fn next_change(&mut self) -> Option<(Change, Vec<String>)> {
        if self.changes.asked.is_some() {
            return None;
        }
        let change = self.changes.waiting.pop_front()?;
        let words = change.words.iter().map(|word| self.changes.given.get(word).unwrap_or(word).clone()).collect();
        Some((change, words))
    }

    /// The computer answered for `change`: with the list as it is, or why it
    /// is as it was. The list is taken in once nothing else is changed.
    fn answered(&mut self, change: &Change, answer: Result<Directory, String>) -> bool {
        match answer {
            Ok(rows) => {
                if let (Some(made), [_, _, name, ..]) = (&change.made, &change.words[..])
                    && let Some(group) = rows.groups.iter().find(|group| group.name == name.trim())
                {
                    self.changes.given.insert(made.clone(), group.id.clone());
                }
                if !self.changes.waiting.is_empty() {
                    self.changes.kept = Some(order_of(rows.workspaces.iter().filter(|ws| !ws.temp), &rows.groups));
                    return false;
                }
                self.changes.kept = None;
                self.take_in(rows);
            }
            Err(why) => {
                // What was changed after it may only make sense with it.
                self.changes.waiting.clear();
                self.changes.refused = Some(why);
                if let Some(kept) = self.changes.kept.take() {
                    self.show_order(&kept);
                    self.name_on();
                }
                self.refresh();
            }
        }
        true
    }

    /// Hears what the computer answered to a change, and asks it for the
    /// next one. Whether the list is another.
    pub(super) fn tend_changes(&mut self, computer: &Connection, view: View) -> bool {
        let mut changed = false;
        if let Some((_, answer)) = &self.changes.asked {
            let answer = match answer.try_recv() {
                Ok(answer) => answer,
                Err(mpsc::TryRecvError::Empty) => return false,
                Err(mpsc::TryRecvError::Disconnected) => Err("The list could not be changed. Try again.".into()),
            };
            if let Some((change, _)) = self.changes.asked.take() {
                changed = self.answered(&change, answer);
            }
        }
        if let Some((change, words)) = self.next_change() {
            let (tx, rx) = mpsc::channel();
            let (computer, waker) = (computer.clone(), view.waker());
            // A thread that does not begin lets go of `tx`, which is heard.
            let _ = std::thread::Builder::new().name("project-order".into()).spawn(move || {
                let words: Vec<&str> = words.iter().map(String::as_str).collect();
                if tx.send(ask(&computer, &words)).is_ok() {
                    waker.wake();
                }
            });
            self.changes.asked = Some((change, rx));
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A list as a computer tells it: `added` as one of the rows has it.
    fn list(rows: &[(&str, &str, usize)], groups: &str) -> String {
        let row = |&(id, root, added): &(&str, &str, usize)| {
            let name = root.rsplit('/').next().unwrap();
            let folder = if id.ends_with("-b") { format!("{root}-{id}") } else { root.to_owned() };
            format!(r#"{{"id":"{id}","root":"{root}","project":"{name}","folder":"{folder}","name":"{id}","branch":"main","git":true,"deletable":false,"added":{added},"terminals":[]}}"#)
        };
        let rows: Vec<_> = rows.iter().map(row).collect();
        format!(r#"{{"version":1,"projectOrder":true,"groups":[{groups}],"agents":[],"workspaces":[{}]}}"#, rows.join(","))
    }

    const THREE: [(&str, &str, usize); 4] = [("a", "/a", 0), ("b", "/b", 1), ("b-b", "/b", 3), ("c", "/c", 2)];

    fn told(body: &str) -> Projects {
        let mut projects = Projects { ready: true, requested: true, ..Default::default() };
        projects.take_in(decode(body).unwrap());
        projects
    }

    /// The projects as they stand, a group's in brackets after its name.
    fn stands(projects: &Projects) -> String {
        let mut words = Vec::<String>::new();
        for ws in projects.saved() {
            let word = match projects.group_of(&ws.root) {
                Some(group) => format!("{}[{}]", group.name, group.projects.concat()),
                None => ws.root.clone(),
            };
            if words.last() != Some(&word) {
                words.push(word);
            }
        }
        words.join(" ")
    }

    fn asked(projects: &mut Projects) -> Vec<String> {
        let (change, words) = projects.next_change().unwrap();
        projects.changes.asked = Some((change, mpsc::channel().1));
        words
    }

    fn answer(projects: &mut Projects, answer: Result<&str, &str>) -> bool {
        let (change, _) = projects.changes.asked.take().unwrap();
        projects.answered(&change, answer.map(|body| decode(body).unwrap()).map_err(str::to_owned))
    }

    #[test]
    fn what_a_person_moves_stands_there_at_once_and_goes_to_the_computer_one_after_the_other() {
        let mut projects = told(&list(&THREE, ""));
        assert_eq!(stands(&projects), "/a /b /c");
        assert_eq!(projects.arrange(&["order", "/c", "before", "/a"]), Ok(None));
        assert_eq!(projects.arrange(&["order", "/a", "after", "/b"]), Ok(None));
        assert_eq!(stands(&projects), "/c /b /a");
        // Where nothing would move, nothing is asked.
        assert!(!projects.moves(&["order", "/a", "after", "/b"]) && projects.moves(&["order", "/a", "before", "/b"]));
        assert_eq!(projects.arrange(&["order", "/a", "after", "/b"]), Ok(None));
        assert_eq!(asked(&mut projects), ["order", "/c", "before", "/a"]);
        assert!(projects.next_change().is_none());
        // The first answer is of a list without the second change: it does
        // not put the project back.
        let [a, b, bb, c] = THREE;
        assert!(!answer(&mut projects, Ok(&list(&[c, a, b, bb], ""))));
        assert_eq!((stands(&projects).as_str(), projects.changing()), ("/c /b /a", true));
        assert_eq!(asked(&mut projects), ["order", "/a", "after", "/b"]);
        assert!(answer(&mut projects, Ok(&list(&[c, b, bb, a], ""))));
        assert_eq!((stands(&projects).as_str(), projects.changing(), projects.refusal()), ("/c /b /a", false, None));
    }

    #[test]
    fn a_group_shows_while_it_is_named_and_the_computer_is_asked_for_it_by_its_name() {
        let work = r#"{"id":"w1","name":"Work","color":"blue","projects":["/b"]}"#;
        let mut projects = told(&list(&THREE, work));
        assert_eq!(projects.begin_group("/b"), Ok(()));
        // Its group had no other project: it is there again if this one is
        // given up.
        assert_eq!((stands(&projects).as_str(), projects.group(NAMING).is_some(), projects.changing()), ("/a New Group[/b] /c", true, false));
        assert_eq!(projects.end_group(None), Ok(()));
        assert_eq!((stands(&projects).as_str(), projects.group("w1").map(|group| group.hue), projects.changing()), ("/a Work[/b] /c", Some(Some(0)), false));
        // A name that cannot be leaves the field where it is.
        projects.begin_group("/c").unwrap();
        assert_eq!(projects.end_group(Some(" ")), Err("A group needs a name.".into()));
        assert_eq!(projects.end_group(Some("work")), Err("There is a group of that name.".into()));
        assert_eq!((stands(&projects).as_str(), projects.changing()), ("/a Work[/b] New Group[/c]", false));
        // A list told meanwhile has it too, and one without its project not.
        projects.take_in(decode(&list(&[THREE[3], THREE[0], THREE[1]], work)).unwrap());
        assert_eq!(stands(&projects), "New Group[/c] /a Work[/b]");
        assert_eq!(projects.end_group(Some("Trials")), Ok(()));
        assert_eq!((stands(&projects).as_str(), projects.group(NAMING).is_none()), ("Trials[/c] /a Work[/b]", true));
        assert_eq!(asked(&mut projects), ["groups", "new", "Trials", "/c"]);
        projects.begin_group("/a").unwrap();
        projects.take_in(decode(&list(&[THREE[3]], "")).unwrap());
        assert_eq!((stands(&projects).as_str(), projects.group(NAMING).is_none()), ("/c", true));
    }

    #[test]
    fn a_change_the_computer_does_not_make_leaves_the_list_as_the_computer_has_it() {
        let mut projects = told(&list(&THREE, ""));
        projects.arrange(&["order", "/c", "before", "/a"]).unwrap();
        projects.arrange(&["order", "/b", "before", "/c"]).unwrap();
        projects.arrange(&["order", "/a", "before", "/b"]).unwrap();
        assert_eq!(stands(&projects), "/a /b /c");
        asked(&mut projects);
        let [a, b, bb, c] = THREE;
        answer(&mut projects, Ok(&list(&[c, a, b, bb], "")));
        asked(&mut projects);
        assert!(answer(&mut projects, Err("studio is not connected. Nothing was moved.")));
        // The first was made; what came after the one that was not is not
        // asked for any more, and the list is read again.
        assert_eq!((stands(&projects).as_str(), projects.changing(), projects.requested), ("/c /a /b", false, false));
        assert_eq!(projects.refusal().as_deref(), Some("studio is not connected. Nothing was moved."));
        assert_eq!(projects.refusal(), None);
    }

    #[test]
    fn a_group_made_here_is_known_by_the_id_it_had_before_its_computer_gave_it_one() {
        let mut projects = told(&list(&THREE, ""));
        let name = projects.free_name();
        let made = projects.arrange(&["groups", "new", &name, "/b", "/a"]).unwrap().unwrap();
        assert_eq!((stands(&projects).as_str(), projects.group(&made).unwrap().hue), ("New Group[/b/a] /c", Some(0)));
        // Named before the computer answered.
        projects.arrange(&["groups", "rename", &made, "Side work"]).unwrap();
        assert_eq!(asked(&mut projects), ["groups", "new", "New Group", "/b", "/a"]);
        let [a, b, bb, c] = THREE;
        let there = |name: &str| list(&[b, bb, a, c], &format!(r#"{{"id":"7f","name":"{name}","color":"blue","projects":["/b","/a"]}}"#));
        answer(&mut projects, Ok(&there("New Group")));
        assert_eq!(asked(&mut projects), ["groups", "rename", "7f", "Side work"]);
        answer(&mut projects, Ok(&there("Side work")));
        assert_eq!((stands(&projects).as_str(), projects.group(&made).unwrap().id.as_str()), ("Side work[/b/a] /c", "7f"));
        // A menu that still has the first id means the same group, and
        // another group made here has an id of its own.
        projects.arrange(&["groups", "color", &made, "red"]).unwrap();
        assert_eq!((projects.group(&made).unwrap().hue, asked(&mut projects)[2].as_str()), (Some(4), "7f"));
        assert_ne!(projects.arrange(&["groups", "new", "Trials", "/c"]).unwrap().unwrap(), made);
    }

    #[test]
    fn a_name_that_cannot_be_is_refused_before_anything_is_asked() {
        let groups = r#"{"id":"7f","name":"Work","color":"green","projects":["/a"]},{"id":"8e","name":"Trials","color":"","projects":["/c"]}"#;
        let [a, b, bb, c] = THREE;
        let mut projects = told(&list(&[a, c, b, bb], groups));
        assert_eq!((stands(&projects).as_str(), projects.groups[0].hue, projects.groups[1].hue), ("Work[/a] Trials[/c] /b", Some(5), None));
        assert_eq!(projects.arrange(&["groups", "rename", "7f", "  "]).unwrap_err(), "A group needs a name.");
        assert_eq!(projects.arrange(&["groups", "rename", "7f", "trials"]).unwrap_err(), "There is a group of that name.");
        assert_eq!(projects.arrange(&["groups", "apart", "9d"]).unwrap_err(), "This group is not in the list any more. Refresh Projects.");
        assert!(!projects.changing());
        // The last project that leaves takes its group with it.
        projects.arrange(&["groups", "put", "/a", "none"]).unwrap();
        assert_eq!(stands(&projects), "/a Trials[/c] /b");
    }

    #[test]
    fn what_goes_by_the_order_of_adding_stays_as_it_is_when_a_project_moves() {
        let mut projects = told(&list(&[("c", "/c", 2), ("b-b", "/b", 3), ("b", "/b", 1), ("a", "/a", 0)], ""));
        assert_eq!(projects.firsts().iter().map(|ws| ws.id.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
        projects.arrange(&["order", "/a", "before", "/c"]).unwrap();
        assert_eq!(projects.firsts().iter().map(|ws| ws.id.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
        // A computer that tells no such order lists as they were added.
        let earlier = list(&[("c", "/c", 7), ("a", "/a", 7)], "").replace(r#","added":7"#, "").replace(r#""projectOrder":true,"groups":[],"#, "");
        let projects = told(&earlier);
        assert_eq!((projects.firsts()[0].id.as_str(), projects.arranges, projects.groups.len()), ("c", false, 0));
    }

    #[test]
    fn a_folder_is_of_the_workspace_that_was_added_first_there_wherever_it_stands() {
        let shared = list(&[("two", "/a", 4), ("one", "/a", 0), ("c", "/c", 2)], "");
        let projects = told(&shared);
        assert_eq!(projects.saved().map(|ws| (ws.id.as_str(), ws.own)).collect::<Vec<_>>(), [("two", false), ("one", true), ("c", true)]);
        assert_eq!(projects.holding("/a/src").unwrap().id, "one");
        assert_eq!(projects.main("/a").unwrap().id, "one");
    }

    #[test]
    fn groups_a_list_tells_have_each_project_once_and_none_that_is_not_there() {
        let groups = r#"{"id":"7f","name":"Work","color":"mauve","projects":["/gone","/b"]},{"id":"8e","name":"Twice","color":"red","projects":["/b"]},{"id":"","name":"Odd","color":"red","projects":["/a"]},7"#;
        let projects = told(&list(&THREE, groups));
        assert_eq!(projects.groups, [ProjectGroup { id: "7f".into(), name: "Work".into(), hue: None, projects: vec!["/b".into()] }]);
    }
}

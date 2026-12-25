//! The Git repositories of a project, as its computer tells them. A row has
//! them where there are more than one, or where its folder has no Git of its
//! own and holds some. Of a project with one repository nothing is told, and
//! the row alone stands for it, as it always did.
use super::*;
use crate::app::{shipping::short, text_field::visible};
use std::path::{Component, Path, PathBuf};

/// What is said of a repository whose folder is not there any more, as its
/// computer says it.
pub const GONE: &str = "Its folder is not there.";

/// More than a project can have (32 beside its own): what a row says beyond
/// these is not read.
const MOST: usize = 64;

/// One of the repositories of a project, or of a piece of work that has a
/// worktree of each.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Repository {
    /// It goes wherever a workspace's id goes. That of the row's own folder
    /// is the row's.
    pub id: String,
    /// What a person reads: its folder's name, with the folder before it
    /// where two are alike.
    pub name: String,
    /// The same as a row and a button say it: a long one is cut so that it
    /// is told apart from the others.
    pub short: String,
    /// The way to it from where an agent starts: "." is that folder.
    pub at: String,
    pub folder: String,
    /// Its folder in the project: the same, but in a piece of work.
    pub source: String,
    pub branch: String,
    /// Its folder is not there any more: [`GONE`].
    pub missing: bool,
}

/// A repository that was taken out of a project which is there still.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Out {
    pub id: String,
    /// The row it was one of, by the id of that.
    row: String,
}

impl Repository {
    /// Words for an agent about this one: it may have started in another, or
    /// above it. As its computer says it of what it hands over itself.
    pub fn about(&self, words: &str) -> String {
        format!("{words}\n\nThis is about the repository {}, in {}.", visible(&self.name), visible(&self.folder))
    }

    /// The line over what is about this one in words for an agent that go on
    /// with another.
    pub fn over(&self) -> String {
        format!("The repository {}, in {}:", visible(&self.name), visible(&self.folder))
    }

    /// Those a row tells, in its order. A row with one that cannot be read
    /// goes on with none, as a project of one repository.
    pub(super) fn all(body: &str, row: &Value) -> Vec<Self> {
        let mut ids = HashSet::new();
        let one = |v: &Value| {
            let given = |key: &str| text(v, key).filter(|text| !text.is_empty());
            let missing = v.get("missing").is_some_and(|flag| matches!(flag.kind, Kind::Bool) && &body[flag.start..flag.end] == "true");
            let told = Self { id: given("id")?, name: given("name")?, short: String::new(), at: given("at")?, folder: given("folder")?, source: given("source")?, branch: text(v, "branch")?, missing };
            ids.insert(told.id.clone()).then_some(told)
        };
        let mut all: Vec<Self> = array(row, "repositories").unwrap_or_default().iter().take(MOST).map(one).collect::<Option<_>>().unwrap_or_default();
        Self::cut_names(&mut all);
        all
    }

    /// The short names of those of a row.
    pub fn cut_names(all: &mut [Self]) {
        let names: Vec<String> = all.iter().map(|one| visible(&one.name)).collect();
        for (one, name) in all.iter_mut().zip(&names) {
            one.short = short(name, names.iter().map(String::as_str));
        }
    }
}

/// The way from the folder an agent works in to another, as it is typed.
pub fn way(from: &str, to: &str) -> String {
    let (from, to): (Vec<&str>, Vec<&str>) = (from.trim_end_matches('/').split('/').collect(), to.trim_end_matches('/').split('/').collect());
    let shared = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let way: Vec<&str> = std::iter::repeat_n("..", from.len() - shared).chain(to[shared..].iter().copied()).collect();
    way.join("/")
}

/// A path without the ".." in it: an agent names a file of another
/// repository from its own folder.
pub fn plain(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => _ = plain.pop(),
            Component::CurDir => {}
            part => plain.push(part),
        }
    }
    plain
}

impl Workspace {
    /// Whether it has more than one repository: what shows them says each by
    /// its name then, and nothing does for one.
    pub fn several(&self) -> bool {
        self.repositories.len() > 1
    }

    /// Whether its files go by the repository they are in, and not by its own
    /// folder: it has several, or its folder has no Git and holds one, which
    /// goes without a name as there is no other.
    pub fn by_repository(&self) -> bool {
        !self.repositories.is_empty()
    }

    /// Whether Git has something to tell of it: its folder is a checkout, or
    /// holds repositories of the project.
    pub fn has_git(&self) -> bool {
        self.git || self.by_repository()
    }

    /// The branch it is on: its own, and in a folder without Git the one that
    /// all of its repositories are on, but for those whose folder is gone.
    pub fn on(&self) -> &str {
        let mut there = self.repositories.iter().filter(|one| !one.missing);
        match there.next() {
            Some(first) if !self.git && there.all(|one| one.branch == first.branch) => &first.branch,
            _ => &self.branch,
        }
    }

    /// The folder it is shown and opened as beside Moonship: of a piece of work
    /// in several repositories the one that has the worktrees of all of them.
    /// In a project's own folder each repository lies where it did.
    pub fn whole(&self) -> &str {
        let mut folder = self.folder.as_str();
        while self.several() && !self.main() && !self.folders().all(|of| std::path::Path::new(of).starts_with(folder)) {
            let Some((above, _)) = folder.rsplit_once('/').filter(|(above, _)| !above.is_empty()) else { return &self.folder };
            folder = above;
        }
        folder
    }

    /// The folders its files are in: its own, and those of its repositories.
    pub fn folders(&self) -> impl Iterator<Item = &str> {
        let others = self.repositories.iter().map(|one| one.folder.as_str()).filter(|folder| *folder != self.folder);
        std::iter::once(self.folder.as_str()).chain(others)
    }

    /// The ids its repositories go by, in its order, each with the name that
    /// sets it apart where there are several: the row's own where that stands
    /// for its one repository.
    pub fn each(&self) -> impl Iterator<Item = (&str, Option<&str>)> {
        let alone = self.repositories.is_empty().then_some((self.id.as_str(), None));
        alone.into_iter().chain(self.repositories.iter().map(|one| (one.id.as_str(), self.several().then_some(one.name.as_str()))))
    }

    /// Each of its repositories by its id, its folder in the project and its
    /// branch: of one alone the row's own.
    pub fn branches(&self) -> impl Iterator<Item = (&str, &str, &str)> {
        let alone = self.repositories.is_empty().then_some((self.id.as_str(), self.root.as_str(), self.branch.as_str()));
        alone.into_iter().chain(self.repositories.iter().map(|one| (one.id.as_str(), one.source.as_str(), one.branch.as_str())))
    }

    /// Whether an id is its own, or that of one of its repositories.
    pub fn holds(&self, id: &str) -> bool {
        self.id == id || self.repositories.iter().any(|repository| repository.id == id)
    }

    /// Its repository of an id, where it tells its repositories.
    pub fn repository(&self, id: &str) -> Option<&Repository> {
        self.repositories.iter().find(|repository| repository.id == id)
    }

    /// The name that sets one of its repositories apart from the others:
    /// none where there is one alone.
    pub fn name_of(&self, id: &str) -> Option<&str> {
        self.repository(id).filter(|_| self.several()).map(|repository| repository.name.as_str())
    }

    /// What is said of the setup of one of several repositories, with a long
    /// name cut as a row and a button have room for it: its computer says it
    /// whole.
    pub fn in_a_row(&self, said: &str) -> String {
        let cut = |head: &str| {
            let rest = said.strip_prefix(head)?;
            let named = |one: &&Repository| rest.strip_prefix(&*one.name).is_some_and(|rest| rest.starts_with([':', ' ']));
            let one = self.repositories.iter().filter(named).max_by_key(|one| one.name.len())?;
            Some(format!("{head}{}{}", one.short, &rest[one.name.len()..]))
        };
        ["Setting up ", "Setup of "].into_iter().find_map(cut).unwrap_or_else(|| said.to_owned())
    }
}

impl Projects {
    /// The row an id is of, be it the row's own or one of its repositories'.
    pub fn row_of(&self, id: &str) -> Option<&Workspace> {
        self.find(id).or_else(|| self.workspaces.iter().find(|ws| ws.holds(id)))
    }

    /// The id of that row, for what is known by rows alone; the same where
    /// none has it.
    pub fn row_id<'a>(&'a self, id: &'a str) -> &'a str {
        self.row_of(id).map_or(id, |ws| &ws.id)
    }

    /// Notes which repositories are gone from a row that stays, as `rows` is
    /// the list from now on, and which are back.
    pub(super) fn note_taken_out(&mut self, rows: &[Workspace]) {
        let there = |id: &str| rows.iter().any(|row| row.holds(id));
        self.out.retain(|out| !there(&out.id));
        let stay = self.workspaces.iter().filter(|ws| rows.iter().any(|row| row.id == ws.id));
        let gone = stay.flat_map(|ws| ws.repositories.iter().filter(|one| !there(&one.id)).map(|one| Out { id: one.id.clone(), row: ws.id.clone() }));
        self.out.extend(gone.filter(|gone| !self.taken_out(&gone.id)).collect::<Vec<_>>());
    }

    /// Whether a repository was taken out of its project, and is not back:
    /// nothing of it shows, and what was open of it waits.
    pub fn taken_out(&self, id: &str) -> bool {
        self.out.iter().any(|out| out.id == id)
    }

    /// The same, of a project that is there still, which it can be back in.
    pub fn waits_out(&self, id: &str) -> bool {
        self.out.iter().any(|out| out.id == id && self.find(&out.row).is_some())
    }

    /// Those that were taken out of the rows that are `of` it: what is open
    /// of them goes wherever its row does.
    pub fn out_of(&self, of: impl Fn(&str) -> bool) -> Vec<Out> {
        self.out.iter().filter(|out| of(&out.row)).cloned().collect()
    }

    /// Another list of the same computer saw these being taken out: this one
    /// knows it too, unless they are back by now.
    pub fn were_taken_out(&mut self, out: Vec<Out>) {
        let news = out.into_iter().filter(|out| !self.taken_out(&out.id) && self.row_of(&out.id).is_none()).collect::<Vec<_>>();
        self.out.extend(news);
    }
}

impl Projects {
    /// The folders whose conversations are those of a row: its own, and those
    /// of its repositories but one that is a project by itself.
    pub fn held_in<'a>(&'a self, ws: &'a Workspace) -> impl Iterator<Item = &'a str> {
        ws.folders().filter(move |folder| *folder == ws.folder || self.own_folder(folder).is_none())
    }
}

/// What a computer tells of several repositories, as the tests of all of
/// Moonship read it.
#[cfg(test)]
pub(crate) mod told {
    use crate::json;

    const TOLD: &str = include_str!("../../../tests/repositories/told.json");

    fn part(part: &str, name: &str) -> &'static str {
        let root = json::parse(TOLD).expect("told.json is JSON");
        let value = root.get(part).and_then(|part| part.get(name)).unwrap_or_else(|| panic!("told.json has no {part} of {name}"));
        &TOLD[value.start..value.end]
    }

    /// The answer of `projects list`, by the name of its shape.
    pub(crate) fn list(name: &str) -> &'static str {
        part("lists", name)
    }

    /// The rows of it.
    pub(crate) fn rows(name: &str) -> Vec<super::Workspace> {
        let mut projects = super::Projects::default();
        projects.take_in(super::decode(list(name)).unwrap());
        projects.workspaces
    }

    /// The answer of `projects ship ROW --repositories`, by the same names.
    pub(crate) fn changes(name: &str) -> &'static str {
        part("changes", name)
    }

    /// What is told of new work and of its end, by the name of the answer.
    pub(crate) fn works(name: &str) -> &'static str {
        part("works", name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_to_a_folder_is_said_from_where_the_agent_works() {
        for (from, to, says) in [
            ("/w/fix/web", "/w/fix/server", "../server"),
            ("/w/fix", "/w/fix/server", "server"),
            ("/w/fix", "/w/fix-server/", "../fix-server"),
            ("/w/fix/acme", "/w/fix/acme/packages/engine", "packages/engine"),
        ] {
            assert_eq!(way(from, to), says, "{from} {to}");
        }
    }

    /// A piece of work in several repositories is shown and opened whole, and
    /// what was said in any of them is its own; a project's own folder is as
    /// it is.
    #[test]
    fn a_piece_of_work_is_one_folder_with_all_of_its_repositories_in_it() {
        let whole = |name: &str| told::rows(name).iter().map(|ws| ws.whole().trim_start_matches("/home/dev/").to_owned()).collect::<Vec<_>>();
        assert_eq!(whole("beside"), ["web", "Moonship Workspaces/web-0000/fix"]);
        assert_eq!(whole("inside a folder"), ["acme", "Moonship Workspaces/acme-0000/fix"]);
        assert_eq!(whole("inside a repository"), ["app"]);
        let mut projects = listed("beside");
        let held = |projects: &Projects| projects.workspaces.iter().map(|ws| projects.held_in(ws).map(|folder| folder.rsplit('/').next().unwrap().to_owned()).collect::<Vec<_>>()).collect::<Vec<_>>();
        assert_eq!(held(&projects), [["web", "server"], ["web", "server"]]);
        // A repository that is a project too has its own.
        let server = Workspace { root: "/home/dev/server".into(), folder: "/home/dev/server".into(), project: "server".into(), ..projects.workspaces[0].clone() };
        projects.workspaces.push(Workspace { repositories: vec![], ..server });
        assert_eq!(held(&projects), [vec!["web"], vec!["web", "server"], vec!["server"]]);
    }

    /// A piece of work is on its branch wherever its agents start; of a
    /// project's folder without Git nothing is said once its repositories are
    /// on others.
    #[test]
    fn a_folder_without_git_is_on_the_branch_all_of_its_repositories_are_on() {
        let on = |name: &str| told::rows(name).iter().map(|ws| ws.on().to_owned()).collect::<Vec<_>>();
        assert_eq!([on("beside"), on("inside a folder"), on("one")], [["main", "ms/fix"], ["main", "ms/fix"], ["main", ""]]);
        let mut acme = told::rows("inside a folder").swap_remove(0);
        acme.repositories[1].branch = "develop".into();
        assert_eq!(acme.on(), "");
        acme.repositories[1] = Repository { missing: true, branch: String::new(), ..acme.repositories[1].clone() };
        assert_eq!(acme.on(), "main");
    }

    /// What was open of a repository that is taken out of a project waits for
    /// it; a workspace that is deleted takes what was open of its own along.
    #[test]
    fn a_repository_taken_out_of_a_project_is_known_until_it_is_back() {
        let mut projects = listed("beside");
        let all = projects.workspaces.clone();
        let [server, of_the_work] = [0, 1].map(|row| all[row].repositories[1].id.clone());
        let mut list = |rows: &[&Workspace]| {
            let rows: Vec<Workspace> = rows.iter().map(|&row| row.clone()).collect();
            projects.note_taken_out(&rows);
            projects.workspaces = rows;
            [&server, &of_the_work].map(|id| projects.taken_out(id))
        };
        let alone = Workspace { repositories: vec![], ..all[0].clone() };
        assert_eq!(list(&[&all[0], &all[1]]), [false, false]);
        assert_eq!(list(&[&alone, &all[1]]), [true, false]);
        assert_eq!(list(&[&alone]), [true, false]);
        assert_eq!(list(&[&all[0]]), [false, false]);
    }

    /// A window that opens for a project never saw what was taken out of it
    /// before: it is told, and knows it until that is back.
    #[test]
    fn another_list_is_told_which_repositories_are_out_of_the_rows_it_gets() {
        let mut projects = listed("beside");
        let [web, fix] = [0, 1].map(|row| projects.workspaces[row].clone());
        let [server, of_the_work] = [&web, &fix].map(|ws| ws.repositories[1].id.clone());
        let without = |ws: &Workspace| Workspace { repositories: vec![], ..ws.clone() };
        projects.note_taken_out(&[without(&web), without(&fix)]);
        projects.workspaces = vec![without(&web), without(&fix)];
        let out_of = |row: &Workspace| projects.out_of(|id| id == row.id);
        assert_eq!([out_of(&web).len(), out_of(&fix).len()], [1, 1]);
        // It hears of them before its own first list, which has one of them.
        let mut other = Projects::default();
        other.were_taken_out(projects.out_of(|_| true));
        other.were_taken_out(out_of(&web));
        assert_eq!(other.out.len(), 2);
        assert!(other.taken_out(&server) && !other.waits_out(&server), "no row of it is known yet");
        let rows = vec![without(&web), fix.clone()];
        other.note_taken_out(&rows);
        other.workspaces = rows;
        assert!(other.taken_out(&server) && other.waits_out(&server) && !other.taken_out(&of_the_work));
        // One that is there is not out, whatever an older list saw.
        other.were_taken_out(out_of(&fix));
        assert!(!other.taken_out(&of_the_work));
        // With its project gone from the list there is nothing to be back in.
        other.workspaces.remove(0);
        assert!(other.taken_out(&server) && !other.waits_out(&server));
    }

    /// What the window hands an agent ends as what the computer hands it.
    #[test]
    fn words_for_an_agent_say_which_repository_they_are_about() {
        let one = Repository { name: "server".into(), folder: "/home/dev/server".into(), ..Repository::default() };
        assert_eq!(one.about("Fix the failed checks."), "Fix the failed checks.\n\nThis is about the repository server, in /home/dev/server.");
    }

    fn listed(name: &str) -> Projects {
        let mut projects = Projects::default();
        projects.take_in(decode(told::list(name)).unwrap());
        projects
    }

    fn names(ws: &Workspace) -> Vec<(&str, &str, &str)> {
        ws.repositories.iter().map(|of| (of.name.as_str(), of.at.as_str(), of.branch.as_str())).collect()
    }

    #[test]
    fn a_row_tells_its_repositories_and_the_id_of_each_leads_back_to_it() {
        let beside = listed("beside");
        assert!(beside.several && !beside.repositories_unread);
        let [web, fix] = &beside.workspaces[..] else { panic!("two rows") };
        assert_eq!(names(web), [("web", ".", "main"), ("server", "../server", "develop")]);
        assert_eq!(names(fix), [("web", ".", "ms/fix"), ("server", "../server", "ms/fix")]);
        // The id of the row's own folder is the row's.
        assert_eq!(fix.repositories[0].id, fix.id);
        assert_eq!((fix.repositories[1].folder.as_str(), fix.repositories[1].source.as_str()), ("/home/dev/Moonship Workspaces/web-0000/fix/server", "/home/dev/server"));
        let of = |id: &str| beside.row_of(id).map(|ws| ws.name.as_str());
        assert_eq!([of(&web.id), of(&web.repositories[1].id), of(&fix.repositories[1].id), of("none")], [Some("main"), Some("main"), Some("ms/fix"), None]);
        assert_eq!((web.name_of(&web.id), web.name_of(&web.repositories[1].id), web.name_of(&fix.repositories[1].id)), (Some("web"), Some("server"), None));
        assert!(web.several() && web.has_git());
    }

    #[test]
    fn a_folder_without_git_has_the_repositories_in_it_and_one_that_is_gone_says_so() {
        let folder = listed("inside a folder");
        let acme = &folder.workspaces[0];
        assert!(!acme.git && acme.has_git() && acme.several());
        assert_eq!(names(acme), [("api", "api", "main"), ("web", "web", "main")]);
        // None of them is the row's own: agents start above them.
        assert!(acme.repositories.iter().all(|of| of.id != acme.id));
        let inside = listed("inside a repository");
        let app = &inside.workspaces[0];
        assert_eq!(app.repositories.iter().map(|of| (of.name.as_str(), of.missing)).collect::<Vec<_>>(), [("app", false), ("engine", false), ("site", true)]);
    }

    #[test]
    fn a_project_of_one_repository_and_a_computer_of_before_tell_none() {
        let one = listed("one");
        assert!(one.several);
        assert!(one.workspaces.iter().all(|ws| ws.repositories.is_empty() && !ws.several()));
        assert_eq!(one.workspaces.iter().map(Workspace::has_git).collect::<Vec<_>>(), [true, false]);
        assert_eq!(one.workspaces[0].name_of(&one.workspaces[0].id), None);
        let before = listed("an earlier version");
        assert!(!before.several && before.workspaces[0].repositories.is_empty());
    }

    #[test]
    fn a_row_whose_repositories_do_not_read_goes_on_as_one_of_a_project_of_one() {
        let row = |more: &str| {
            let body = format!(r#"{{"version":1,"workspaces":[{{"id":"a","project":"web","root":"/web","name":"main","folder":"/web","git":true,"branch":"main","terminals":[]{more}}}],"agents":[],"projectRepositories":true,"repositoriesUnread":true}}"#);
            let listing = decode(&body).unwrap();
            assert!(listing.several && listing.repositories_unread);
            listing.workspaces[0].repositories.len()
        };
        let one = |id: &str, folder: &str| format!(r#"{{"id":"{id}","name":"web","at":".","folder":"{folder}","source":"/web","branch":"main"}}"#);
        assert_eq!(row(&format!(r#","repositories":[{},{}]"#, one("a", "/web"), one("b", "/server"))), 2);
        // An id twice, one without a folder, one that shows as it is not.
        assert_eq!(row(&format!(r#","repositories":[{},{}]"#, one("a", "/web"), one("a", "/server"))), 0);
        assert_eq!(row(&format!(r#","repositories":[{},{}]"#, one("a", "/web"), one("b", ""))), 0);
        assert_eq!(row(&format!(r#","repositories":[{}]"#, one("a", r"/web\u001b"))), 0);
        assert_eq!(row(r#","repositories":{}"#), 0);
    }
}

//! Where new work goes: the halves under the words, the project's own
//! folder and a new branch, both always in sight, each with one line that
//! says what happens to the files there. Where there is nothing to choose
//! there is one alone, which says why; and the folder of a piece of work
//! that is there already stands as one with a ×, which brings the two back.
use super::*;
use crate::app::page::names;

/// Where a new branch starts, as its half says it after "from": each way in
/// its pieces, those that are a branch's name marked. The first way that has
/// room is said; one repository has one, and none is known while there is
/// none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Starts(pub Vec<Vec<(String, bool)>>);

impl Starts {
    /// From one branch, by its name.
    pub fn one(from: String) -> Self {
        Self(if from.is_empty() { vec![] } else { vec![vec![(from, true)]] })
    }

    /// The fullest way, in words.
    pub fn words(&self) -> String {
        self.0.first().into_iter().flatten().map(|(words, _)| words.as_str()).collect()
    }
}

/// `all` by what comes first in each, in the order that comes in.
pub(super) fn grouped(all: impl Iterator<Item = (String, String)>) -> Vec<(String, Vec<String>)> {
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for (by, one) in all {
        match groups.iter_mut().find(|(known, _)| *known == by) {
            Some((_, within)) => within.push(one),
            None => groups.push((by, vec![one])),
        }
    }
    groups
}

/// What a half says under its title.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Says {
    Words(String),
    /// Who is at work there, in the colour of what waits for you.
    Busy(String),
    /// The branch chosen: its name, none while nothing names it, and what
    /// it starts from, empty while that is not known.
    Branch(Option<String>, Starts),
}

impl Says {
    /// The whole of it in words, as its tip and the seam say it.
    pub(super) fn words(&self) -> String {
        match self {
            Says::Words(words) | Says::Busy(words) => words.clone(),
            Says::Branch(None, from) if from.0.is_empty() => NAMED.into(),
            Says::Branch(None, from) => format!("{NAMED}, from {}", from.words()),
            Says::Branch(Some(name), from) if from.0.is_empty() => name.clone(),
            Says::Branch(Some(name), from) => format!("{name} from {}", from.words()),
        }
    }
}

/// What a branch without a name yet will be called.
pub(super) const NAMED: &str = "Named after your task";

/// A half: what a press on it does, a word the seam knows it by, and what
/// it shows.
#[derive(Clone, Debug)]
pub(super) struct Half {
    pub part: Part,
    pub word: &'static str,
    pub icon: Icon,
    pub title: String,
    pub says: Says,
    pub chosen: bool,
    /// There is no other: it stands without a tick, and nothing is chosen
    /// by a press on it.
    pub alone: bool,
}

/// A folder as its computer has it: from `~` on this one.
fn shown_folder(root: &str, local: bool) -> String {
    let home = std::env::var("HOME").ok().filter(|home| local && home.starts_with('/') && home.len() > 1);
    match home.and_then(|home| root.strip_prefix(&home).map(str::to_owned)) {
        Some(rest) if rest.starts_with('/') => format!("~{rest}"),
        _ => root.to_owned(),
    }
}

/// Who is at work in a folder, each by name and whether it waits for you,
/// in one line that says where, "there" or "in server"; none where nobody is.
pub(super) fn at_work(there: &[(String, bool)], place: &str) -> Option<String> {
    let waits = there.iter().all(|(_, waits)| *waits);
    let who = match there {
        [] => return None,
        [(one, _)] if waits => return Some(format!("{one} waits for you {place}")),
        [(one, _)] => return Some(format!("{one} is at work {place} now")),
        [(one, _), (two, _)] if one != two => format!("{one} and {two}"),
        more => format!("{} agents", more.len()),
    };
    Some(if waits { format!("{who} wait for you {place}") } else { format!("{who} are at work {place} now") })
}

/// How many files of a project's own folders are not committed, none while
/// that is not known; on another computer, that and the project by name.
fn with_files(changed: Option<usize>, away: Option<(&str, &str)>) -> String {
    match (changed.filter(|n| *n > 0), away) {
        (Some(1), None) => "with your 1 uncommitted file".to_owned(),
        (Some(n), None) => format!("with your {n} uncommitted files"),
        (Some(1), Some((computer, _))) => format!("with 1 uncommitted file on {computer}"),
        (Some(n), Some((computer, _))) => format!("with {n} uncommitted files on {computer}"),
        (None, None) => "in your own files".to_owned(),
        (None, Some((computer, project))) => format!("in {project}’s own files on {computer}"),
    }
}

/// What work in a project's own folder goes on with: the branch checked out
/// there, or the commit where it is on none, and the files as they are.
fn own_files(on: &str, detached: bool, changed: Option<usize>, away: Option<(&str, &str)>) -> String {
    let files = with_files(changed, away);
    match (on, detached) {
        ("", _) => crate::app::new_tab::capital_first(&files),
        (commit, true) => format!("On commit {commit}, {files}"),
        (branch, false) => format!("On {branch}, {files}"),
    }
}

/// The same in several repositories, of which `on` tells what each is on, as
/// far as that is known, and its name. More than three are counted, unless
/// `all` are to be named.
fn own_files_of(on: Vec<(String, String)>, count: usize, all: bool, changed: Option<usize>, away: Option<(&str, &str)>) -> String {
    let files = with_files(changed, away);
    if count > 3 && !all {
        return if changed.is_some_and(|n| n > 0) { format!("In {count} repositories, {files}") } else { format!("{}, in {count} repositories", crate::app::new_tab::capital_first(&files)) };
    }
    let whole = |within: &[String]| match within {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    };
    let on: Vec<String> = grouped(on.into_iter().filter(|(on, _)| !on.is_empty())).iter().map(|(on, within)| format!("{on} in {}", whole(within))).collect();
    if on.is_empty() { crate::app::new_tab::capital_first(&files) } else { format!("On {}, {files}", on.join(", ")) }
}

impl NewWorkspace {
    /// Where the work can go, as the card shows it.
    pub(super) fn halves(&self, bar: &Bar) -> Vec<Half> {
        let Some(source) = &self.source else { return vec![self.no_folder()] };
        if let Place::Work(work) = &self.place {
            let on = if work.branch.is_empty() { "In the folder it already has".to_owned() } else { format!("On {}, in the folder it already has", visible(&work.branch)) };
            return vec![Half {
                part: Part::Clear,
                word: "work",
                icon: if work.branch.is_empty() { Icon::Folder } else { Icon::Branch },
                title: visible(&work.name),
                says: at_work(&bar.at_work_in(&work.folder), "there").map_or(Says::Words(on), Says::Busy),
                chosen: true,
                alone: true,
            }];
        }
        let there = Self::busy(source, bar);
        let folder = Half { part: Part::Folder, word: "folder", icon: Icon::Folder, title: "Project Folder".into(), says: Says::Words(String::new()), chosen: true, alone: true };
        if !self.branching() {
            // One place there is, and why.
            let why = if source.temp {
                "Keep it to start branches.".to_owned()
            } else if let Some(stuck) = self.several.as_ref().and_then(Several::stuck) {
                stuck
            } else if source.git {
                "Make the first commit to start branches.".to_owned()
            } else {
                "Without Git there are no branches.".to_owned()
            };
            let says = match there {
                Some(there) => Says::Busy(format!("{there}. {why}")),
                None if source.temp => Says::Words(format!("Works in this temp project itself. {why}")),
                None => {
                    let on = if self.connection.remote() { format!(", on {}", self.computer()) } else { String::new() };
                    Says::Words(format!("Works in {} itself{on}. {why}", shown_folder(source.own().1, !self.connection.remote())))
                }
            };
            return vec![Half { says, ..folder }];
        }
        let branches = self.place.branches();
        let branch = Half { part: Part::NewBranch, word: "branch", icon: Icon::Branch, title: "New Branch".into(), says: self.branch_says(), chosen: branches, alone: source.beside };
        if source.beside {
            // The project's own folder is not in the list: the line under
            // the card says so.
            return vec![branch];
        }
        vec![Half { says: there.map_or_else(|| Says::Words(self.folder_says(source, false)), Says::Busy), chosen: !branches, alone: false, ..folder }, branch]
    }

    /// Without a project, the one thing asked for: its folder.
    fn no_folder(&self) -> Half {
        let on = if self.connection.remote() {
            self.computer()
        } else if cfg!(target_os = "linux") {
            "this computer"
        } else {
            "this Mac"
        };
        let (title, says) = match (self.adding, self.waiting) {
            (false, _) => ("Choose a Folder…", format!("A project is a folder on {on}. Nothing in it is copied or moved.")),
            (true, false) => ("Reading the Folder…", "It becomes a project. Nothing in it is copied or moved.".into()),
            (true, true) => ("Reading the Folder…", "The work starts once it is read.".into()),
        };
        Half { part: Part::Choose, word: "choose", icon: Icon::Folder, title: title.into(), says: Says::Words(says), chosen: true, alone: true }
    }

    /// Who is at work in the project's own folders: where that is another
    /// repository than the one its agents start in, it is named.
    fn busy(source: &Source, bar: &Bar) -> Option<String> {
        let own = source.own().1;
        let mut there = bar.at_work_in(own);
        let others = source.each.iter().filter(|one| one.folder != own).map(|one| (visible(&one.name), bar.at_work_in(&one.folder)));
        let others: Vec<(String, Vec<(String, bool)>)> = others.filter(|(_, who)| !who.is_empty()).collect();
        let place = if there.is_empty() && !others.is_empty() {
            format!("in {}", names(&others.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>()))
        } else {
            "there".to_owned()
        };
        there.extend(others.into_iter().flat_map(|(_, who)| who));
        at_work(&there, &place)
    }

    /// Whether somebody is at work in one of them.
    pub(super) fn busy_now(&self, bar: &Bar) -> bool {
        self.source.as_ref().is_some_and(|source| Self::busy(source, bar).is_some())
    }

    /// What happens to the files in the project's own folder: the branch it
    /// is on, and those not committed, once Git told how many. Of several
    /// repositories it is so in each, and `all` are named where there is
    /// room for them.
    pub(super) fn folder_says(&self, source: &Source, all: bool) -> String {
        // What is checked out there was read with the branches; not where
        // they are a checkout's beside it.
        let read = source.own.is_none();
        if source.each.len() > 1 {
            // The list may not have it yet that a folder is gone.
            let gone = |one: &Each| self.several.as_ref().is_some_and(|several| several.gone(&one.id));
            let there = source.each.iter().filter(|one| !one.missing && !gone(one));
            let on: Vec<(String, String)> = there.map(|one| (self.several.as_ref().filter(|_| read).and_then(|several| several.on(&one.id)).unwrap_or_else(|| visible(&one.branch)), visible(&one.name))).collect();
            let away = self.connection.remote().then(|| (self.computer(), visible(&source.project)));
            let count = on.len();
            return own_files_of(on, count, all, self.changed, away.as_ref().map(|(computer, project)| (*computer, project.as_str())));
        }
        let detached = read && matches!(&self.known, Known::Read(project) if project.bases.first().is_some_and(|base| base.name == "HEAD"));
        let on = if read { self.here() } else { source.own().2 };
        let away = self.connection.remote().then(|| (self.computer(), visible(&source.project)));
        own_files(&visible(on), detached, self.changed, away.as_ref().map(|(computer, project)| (*computer, project.as_str())))
    }

    /// What a new branch comes to: where it starts, and once it is chosen
    /// its name, which follows the words.
    pub(super) fn branch_says(&self) -> Says {
        let several = self.several.as_ref();
        let from = several.map_or_else(|| Starts::one(visible(&self.base_says())), Several::starts);
        if !self.place.branches() {
            let own = if several.is_some() { "" } else { ", in a folder of its own" };
            return Says::Words(if from.0.is_empty() { "In a folder of its own".into() } else { format!("From {}{own}", from.words()) });
        }
        let named = !self.composer.text().trim().is_empty() || !self.name.value.trim().is_empty() || !self.branch_name.value.trim().is_empty() && self.branch_editable();
        Says::Branch(named.then(|| visible(&self.branch_shown())), from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_projects_folder_says_what_happens_to_the_files_there() {
        assert_eq!(own_files("main", false, None, None), "On main, in your own files");
        assert_eq!(own_files("main", false, Some(0), None), "On main, in your own files");
        assert_eq!(own_files("main", false, Some(1), None), "On main, with your 1 uncommitted file");
        assert_eq!(own_files("main", false, Some(3), None), "On main, with your 3 uncommitted files");
        // On no branch the commit is said; where neither is known, no more
        // than is known.
        assert_eq!(own_files("1f13b37c0", true, Some(2), None), "On commit 1f13b37c0, with your 2 uncommitted files");
        assert_eq!(own_files("", false, None, None), "In your own files");
        // On another computer the files are not the ones at hand.
        assert_eq!(own_files("main", false, None, Some(("studio", "ingest"))), "On main, in ingest’s own files on studio");
        assert_eq!(own_files("main", false, Some(3), Some(("studio", "ingest"))), "On main, with 3 uncommitted files on studio");
    }

    #[test]
    fn of_several_repositories_each_is_said_with_what_it_is_on_and_more_than_three_are_counted() {
        let on = |all: &[(&str, &str)]| all.iter().map(|(on, name)| ((*on).to_owned(), (*name).to_owned())).collect::<Vec<_>>();
        let says = |all: &[(&str, &str)], changed| own_files_of(on(all), all.len(), false, changed, None);
        assert_eq!(says(&[("main", "web"), ("main", "server")], Some(4)), "On main in web and server, with your 4 uncommitted files");
        assert_eq!(says(&[("main", "web"), ("dev", "server")], Some(4)), "On main in web, dev in server, with your 4 uncommitted files");
        assert_eq!(says(&[("main", "web"), ("commit 1f13b37c0", "server"), ("main", "docs")], None), "On main in web and docs, commit 1f13b37c0 in server, in your own files");
        // Of one that is on nothing known no more is said than that.
        assert_eq!(says(&[("main", "web"), ("", "server")], Some(1)), "On main in web, with your 1 uncommitted file");
        assert_eq!(says(&[("", "web"), ("", "server")], None), "In your own files");
        let many = [("main", "web"), ("main", "server"), ("dev", "docs"), ("main", "ui"), ("main", "tools")];
        assert_eq!(says(&many, Some(4)), "In 5 repositories, with your 4 uncommitted files");
        assert_eq!(says(&many, Some(0)), "In your own files, in 5 repositories");
        assert_eq!(own_files_of(on(&many), 5, true, Some(4), None), "On main in web, server, ui and tools, dev in docs, with your 4 uncommitted files");
        assert_eq!(own_files_of(on(&many[..2]), 2, false, Some(4), Some(("studio", "web"))), "On main in web and server, with 4 uncommitted files on studio");
    }

    #[test]
    fn who_is_at_work_in_a_folder_is_named_up_to_two_and_counted_from_three() {
        let says = |there: &[(&str, bool)]| at_work(&there.iter().map(|(name, waits)| ((*name).to_owned(), *waits)).collect::<Vec<_>>(), "there");
        assert_eq!(says(&[]), None);
        assert_eq!(says(&[("Claude Code", false)]).as_deref(), Some("Claude Code is at work there now"));
        assert_eq!(says(&[("Codex", true)]).as_deref(), Some("Codex waits for you there"));
        assert_eq!(says(&[("Claude Code", false), ("Codex", false)]).as_deref(), Some("Claude Code and Codex are at work there now"));
        // One that waits is still there while another works.
        assert_eq!(says(&[("Claude Code", false), ("Codex", true)]).as_deref(), Some("Claude Code and Codex are at work there now"));
        assert_eq!(says(&[("Claude Code", true), ("Codex", true)]).as_deref(), Some("Claude Code and Codex wait for you there"));
        assert_eq!(says(&[("Claude Code", false), ("Claude Code", false)]).as_deref(), Some("2 agents are at work there now"));
        assert_eq!(says(&[("Claude Code", false), ("Codex", true), ("Claude Code", false)]).as_deref(), Some("3 agents are at work there now"));
    }
}

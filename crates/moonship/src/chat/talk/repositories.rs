//! What the whole conversation changed in each Git repository of its work
//! (0.54): from where the first turn that changed any there began, as far back
//! as its files are kept, to where the last one ended, with the branch that is
//! checked out there now and the pull request of it. In a project with one
//! repository its turns say all there is, and nothing is offered.

use super::*;
use crate::chat::checkpoint::Repo;
use crate::chat::holds;
use crate::chat::journal::read_in;
use crate::chat::pulls::Pull;
use crate::chat::several::{Place, each};
use crate::projects::pull_facts as facts;
use std::path::Path;

/// As it is asked for, and offered.
pub(super) const ASKED: &str = "repositories";
/// How many of the last turns are looked at for whether there are several.
const LAST: usize = 6;

/// What the turns tell of one repository.
#[derive(Debug, Default, PartialEq)]
struct Told {
    place: Place,
    /// The trees that each turn's changes lie between, one after the other.
    spans: Vec<(String, String)>,
}

/// Of the turns of a conversation in `folder`, in their order: the repository
/// of that first, the others as they came to it.
fn told(turns: impl IntoIterator<Item = J>, folder: &Path) -> Vec<Told> {
    let mut all: Vec<Told> = Vec::new();
    for turn in turns {
        let Some(first) = turn.get(CHECKPOINT) else { continue };
        let others = first.arr("others").iter().map(|one| (Place::of(one), one, one));
        for (place, told, counts) in std::iter::once((Place::of(first), first, &turn)).chain(others) {
            // One from before the project had another has no name: it is of
            // the one that the conversation is in.
            let at = match &place {
                Some(place) => all.iter().position(|one| one.place.folder == place.folder || one.place.folder.as_os_str().is_empty() && place.holds(folder)),
                None => all.iter().position(|one| one.place.folder.as_os_str().is_empty() || one.place.holds(folder)),
            };
            let at = at.unwrap_or_else(|| {
                all.push(Told::default());
                all.len() - 1
            });
            if let Some(place) = place {
                all[at].place = place;
            }
            let changed = counts.num("files").is_some_and(|files| files > 0.0);
            let trees = told.str("base").or(told.str("before")).zip(told.str("after")).filter(|_| changed);
            all[at].spans.extend(trees.map(|(from, to)| (from.to_owned(), to.to_owned())));
        }
    }
    all.retain(|one| !one.place.folder.as_os_str().is_empty());
    all
}

/// The pull request that `branch` of the repository of `folder` has: of those
/// of the conversation, each with how it stands, the one of the branch before
/// the last that came; else the one that a workspace here has on it.
fn pull_of(folder: &str, branch: Option<&str>, known: &[(Pull, Option<J>)]) -> Option<J> {
    let own = || known.iter().filter(|(pull, _)| facts::own(folder, pull));
    let of_it = |(_, fact): &&(Pull, Option<J>)| branch.is_some() && fact.as_ref().and_then(|fact| fact.str("branch")) == branch;
    let (pull, fact) = own().find(of_it).or_else(|| own().next_back()).cloned().or_else(|| {
        let pull = facts::of_folder(folder, branch?)?;
        let fact = facts::read().into_iter().find(|fact| fact.str("url") == Some(pull.url.as_str()));
        Some((pull, fact))
    })?;
    let mut told = pull.json();
    for key in ["title", "state"] {
        if let Some(value) = fact.as_ref().and_then(|fact| fact.get(key)) {
            told.set(key, value.clone());
        }
    }
    Some(told)
}

impl Told {
    fn json(&self, pulls: &[(Pull, Option<J>)]) -> J {
        let mut told = self.place.json();
        let folder = self.place.folder.to_string_lossy();
        let branch = holds::branch(&folder);
        if let Some(branch) = &branch {
            told.set("branch", branch.as_str());
        }
        if self.spans.is_empty() {
            for key in ["files", "add", "del"] {
                told.set(key, 0u64);
            }
        } else if let Some(repo) = Repo::of(&self.place.folder) {
            // The oldest go once there are many: from where they are kept.
            let from = self.spans.iter().map(|(from, _)| from).find(|tree| repo.has(tree));
            let to = self.spans.iter().rev().map(|(_, to)| to).find(|tree| repo.has(tree));
            if let Some(Ok((counts, _))) = from.zip(to).map(|(from, to)| repo.between(from, to)) {
                counts.tell(&mut told);
                told.remove("named");
            }
        }
        if let Some(pull) = pull_of(&folder, branch.as_deref(), pulls) {
            told.set("pull", pull);
        }
        told
    }
}

impl Talk {
    /// Whether the work has more than one repository, as its last turns tell.
    pub(super) fn has_several(&self) -> bool {
        let turns = self.entries.iter().rev().filter(|entry| entry.kind == "turn").take(LAST);
        turns.filter_map(|turn| turn.item.as_ref()?.get(CHECKPOINT)).next().is_some_and(|told| !told.arr("others").is_empty())
    }

    /// Answers `key` with them, later: Git reads the disk of each.
    pub(super) fn repositories(&mut self, key: &str) {
        let turns: Vec<Result<J, (u64, u32)>> = self.entries.iter().filter(|entry| entry.kind == "turn").filter_map(|entry| entry.item.clone().map(Ok).or(entry.place.map(Err))).collect();
        let (folder, journal, pulls) = (self.folder().to_owned(), self.journal.beside(), self.pulls_known());
        self.later.job(ASKED, key, false, move || {
            let read = turns.into_iter().filter_map(|turn| turn.map_or_else(|place| read_in(journal.as_ref()?, place), Some));
            let all = told(read, Path::new(&folder));
            Ok(J::obj().with(ASKED, J::Arr(each(all, |one| one.json(&pulls)))))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(text: &str) -> J {
        J::parse(text).unwrap()
    }

    #[test]
    fn each_repository_goes_from_the_first_turn_that_changed_it_to_the_last() {
        let turns = [
            // From before the project had another.
            r#"{"kind":"turn","files":1,"checkpoint":{"before":"a0","after":"a1"}}"#,
            // Its files were elsewhere, or nobody could tell whose they are.
            r#"{"kind":"turn","checkpoint":{"why":"its files were in ~ then."}}"#,
            r#"{"kind":"turn"}"#,
            r#"{"kind":"turn","files":0,"checkpoint":{"id":"w","name":"web","folder":"/dev/web","before":"a1","after":"a1","others":[{"id":"s","name":"server","folder":"/dev/server","before":"b0","after":"b1","files":2}]}}"#,
            r#"{"kind":"turn","files":3,"checkpoint":{"id":"w","name":"web","folder":"/dev/web","before":"a1","base":"a2","after":"a3","others":[{"id":"s","name":"server","folder":"/dev/server","why":"another agent worked in it at the same time."},{"id":"d","name":"docs","folder":"/dev/docs","before":"c0","after":"c0","files":0}]}}"#,
        ];
        let all = told(turns.map(turn), Path::new("/dev/web/src"));
        let said: Vec<(&str, Vec<(&str, &str)>)> = all.iter().map(|one| (one.place.name.as_str(), one.spans.iter().map(|(from, to)| (from.as_str(), to.as_str())).collect())).collect();
        assert_eq!(said, [("web", vec![("a0", "a1"), ("a2", "a3")]), ("server", vec![("b0", "b1")]), ("docs", vec![])]);
        // One repository alone is told by its turns.
        assert_eq!(told([turn(turns[0])], Path::new("/dev/web")), []);
    }

    #[test]
    fn what_all_turns_changed_together_is_counted_in_each_repository() {
        // As a project's folder is named, with no link in it.
        let lab = std::env::temp_dir().canonicalize().unwrap().join(format!("ms-talk-repositories-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&lab);
        let git = |folder: &Path, words: &[&str]| {
            let out = std::process::Command::new(crate::review::ship::which::git()).arg("-C").arg(folder).args(["-c", "user.name=Ada", "-c", "user.email=ada@example.com"]).args(words).output().unwrap();
            assert!(out.status.success(), "{words:?}: {}", String::from_utf8_lossy(&out.stderr));
            String::from_utf8(out.stdout).unwrap().trim().to_owned()
        };
        let made = ["web", "server"].map(|name| {
            let folder = lab.join(name);
            std::fs::create_dir_all(&folder).unwrap();
            git(&folder, &["init", "-q", "-b", "ada/login"]);
            let mut trees = Vec::new();
            for text in ["one\n", "one\ntwo\n", "one\ntwo\nthree\n"] {
                std::fs::write(folder.join("notes.txt"), text).unwrap();
                git(&folder, &["add", "."]);
                trees.push(git(&folder, &["write-tree"]));
            }
            (folder, trees)
        });
        let [(web, a), (server, b)] = &made;
        let gone = "0123456789012345678901234567890123456789";
        let turns = [
            // Its files are kept no longer: from the next one on.
            format!(r#"{{"kind":"turn","files":4,"checkpoint":{{"before":"{gone}","after":"{gone}"}}}}"#),
            format!(r#"{{"kind":"turn","files":1,"checkpoint":{{"id":"w","name":"web","folder":"{}","before":"{}","after":"{}","others":[{{"id":"s","name":"server","folder":"{}","before":"{}","after":"{}","files":0}}]}}}}"#, web.display(), a[0], a[1], server.display(), b[0], b[0]),
            format!(r#"{{"kind":"turn","files":1,"checkpoint":{{"id":"w","name":"web","folder":"{}","before":"{}","after":"{}"}}}}"#, web.display(), a[1], a[2]),
        ];
        let known = [(Pull::at("https://github.com/team/web/pull/12").unwrap(), Some(turn(r#"{"branch":"ada/login","state":"open"}"#)))];
        git(web, &["remote", "add", "origin", "https://github.com/team/web.git"]);
        let all: Vec<String> = told(turns.map(|text| turn(&text)), web).iter().map(|one| one.json(&known).text()).collect();
        let of = |id: &str, folder: &Path, files: u64, add: u64, more: &str| format!(r#"{{"id":"{}","name":"{id}","folder":"{}","branch":"ada/login","files":{files},"add":{add},"del":0{more}}}"#, &id[..1], folder.display());
        assert_eq!(all, [of("web", web, 1, 2, r#","pull":{"url":"https://github.com/team/web/pull/12","repo":"team/web","number":12,"state":"open"}"#), of("server", server, 0, 0, "")]);
        let _ = std::fs::remove_dir_all(&lab);
    }
}

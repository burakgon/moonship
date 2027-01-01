//! What the whole conversation changed, said once in the card about it
//! (0.53): a line for each repository it changed something in, with the
//! branch it was on there last and the lines it added and took away; pressed,
//! all of that opens as one change. And every pull request it told of.

use super::model::Conversation;
use super::several::{self, CHECKPOINT, Part};
use crate::chat::js::J;

/// No more pull requests are named than these, those told of last.
const PULLS: usize = 4;

/// What it changed in one repository.
#[derive(Debug, Clone, PartialEq)]
pub struct Whole {
    /// What the line calls it: its branch, with the repository's name before
    /// it where the project has several.
    pub called: String,
    pub add: u64,
    pub del: u64,
    /// From where the first of its turns began to where the last ended.
    pub part: Part,
}

/// Each repository the conversation changed, in the order they were.
pub fn changed(conv: &Conversation) -> Vec<Whole> {
    let turns = || conv.items.iter().filter(|item| item.kind == "turn").map(|item| &item.j);
    let mut all: Vec<Whole> = several::over(turns()).into_iter().filter(|part| part.trees.is_some() && part.files != Some(0)).map(|part| Whole { called: String::new(), add: 0, del: 0, part }).collect();
    let several = all.iter().any(|one| !one.part.name.is_empty()) && turns().any(|turn| turn.get(CHECKPOINT).is_some_and(|first| !first.arr("others").is_empty()));
    let mut branches = vec![String::new(); all.len()];
    for turn in turns() {
        let first = turn.get(CHECKPOINT);
        let places = std::iter::once(first).chain(first.into_iter().flat_map(|first| first.arr("others")).map(Some));
        for ((part, counts), place) in several::parts(turn).iter().zip(several::counts(turn)).zip(places) {
            let Some(at) = all.iter().position(|one| one.part.place() == part.place()) else { continue };
            let count = |key: &str| counts.num(key).filter(|n| *n > 0.).unwrap_or(0.) as u64;
            all[at].add = all[at].add.saturating_add(count("add"));
            all[at].del = all[at].del.saturating_add(count("del"));
            if let Some(branch) = place.and_then(|place: &J| place.str("branch")).filter(|branch| !branch.is_empty()) {
                branch.clone_into(&mut branches[at]);
            }
        }
    }
    for (one, branch) in all.iter_mut().zip(branches) {
        let name = if several { one.part.name.as_str() } else { "" };
        one.called = [name, &branch].into_iter().filter(|words| !words.is_empty()).collect::<Vec<_>>().join(" · ");
        if one.called.is_empty() {
            one.called = crate::app::changes::ALL_OF_CHAT.to_owned();
        }
    }
    all.retain(|one| one.add > 0 || one.del > 0);
    all
}

/// The pull requests the commands of the conversation told of, each once, by
/// its number and its address: the one told of last first.
pub fn pulls(conv: &Conversation) -> Vec<(String, String)> {
    let mut all: Vec<(String, String)> = Vec::new();
    for item in conv.items.iter().rev().filter(|item| item.kind == "step" && item.str("verb") == "run") {
        if let Some(pull) = last_pull(item.str("out"))
            && !all.contains(&pull)
        {
            all.push(pull);
            if all.len() == PULLS {
                break;
            }
        }
    }
    all
}

/// The last one a command printed.
fn last_pull(out: &str) -> Option<(String, String)> {
    let at = out.rfind("https://github.com/")?;
    let rest = &out[at..];
    let end = rest.find(|c: char| c.is_whitespace() || "\"'<>)]".contains(c)).unwrap_or(rest.len());
    let url = &rest[..end];
    let (head, number) = url.rsplit_once("/pull/")?;
    let number: String = number.chars().take_while(char::is_ascii_digit).collect();
    (!number.is_empty() && head.matches('/').count() == 4).then(|| (number.clone(), format!("{head}/pull/{number}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conv(items: &[&str]) -> Conversation {
        let mut conv = Conversation::default();
        conv.apply(&J::parse(&format!(r#"{{"n":1,"set":[{}]}}"#, items.join(","))).unwrap());
        conv
    }

    #[test]
    fn all_its_turns_are_one_change_with_the_branch_it_ended_on() {
        let turn = |id: &str, add: u32, files: u32, branch: &str, before: &str, after: &str| format!(r#"{{"id":"{id}","kind":"turn","end":"done","files":{files},"add":{add},"del":1,"checkpoint":{{"before":"{before}","after":"{after}","branch":"{branch}"}}}}"#);
        let turns = [turn("t1", 4, 1, "main", "a", "b"), turn("t2", 6, 2, "login-fix", "b", "c")];
        let all = changed(&conv(&turns.iter().map(String::as_str).collect::<Vec<_>>()));
        assert_eq!(all.len(), 1);
        assert_eq!((all[0].called.as_str(), all[0].add, all[0].del), ("login-fix", 10, 2));
        assert_eq!(all[0].part.trees, Some(("a".into(), "c".into())));
        // Nothing was changed: no line.
        assert!(changed(&conv(&[r#"{"id":"t1","kind":"turn","end":"done","files":0,"add":0,"del":0,"checkpoint":{"before":"a","after":"a","branch":"main"}}"#])).is_empty());
    }

    #[test]
    fn of_several_repositories_each_has_its_own_line() {
        let turn = r#"{"id":"t1","kind":"turn","end":"done","files":1,"add":3,"del":0,"checkpoint":{"id":"w","name":"web","folder":"/w/orbit/web","before":"a","after":"b","branch":"login-fix","others":[{"id":"s","name":"server","folder":"/w/orbit/server","before":"c","after":"d","branch":"main","files":2,"add":5,"del":7}]}}"#;
        let all = changed(&conv(&[turn]));
        assert_eq!(all.iter().map(|one| (one.called.as_str(), one.add, one.del)).collect::<Vec<_>>(), [("web · login-fix", 3, 0), ("server · main", 5, 7)]);
    }

    #[test]
    fn each_pull_request_is_named_once_the_latest_first() {
        let step = |id: &str, out: &str| format!(r#"{{"id":"{id}","kind":"step","verb":"run","state":"done","out":"{out}"}}"#);
        let steps = [step("a", "https://github.com/bgn/orbit/pull/41\\n"), step("b", "see https://github.com/bgn/orbit/pull/42"), step("c", "https://github.com/bgn/orbit/pull/41/files"), step("d", "https://github.com/bgn/orbit")];
        let told = pulls(&conv(&steps.iter().map(String::as_str).collect::<Vec<_>>()));
        assert_eq!(told.iter().map(|(number, _)| number.as_str()).collect::<Vec<_>>(), ["41", "42"]);
        assert_eq!(told[0].1, "https://github.com/bgn/orbit/pull/41");
    }
}

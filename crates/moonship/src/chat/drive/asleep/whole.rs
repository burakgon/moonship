//! A conversation as a whole, as the follower of its agent told it, and the
//! file it is kept in while the agent sleeps. One JSON object a line: first
//! whose it is and how its chat stood, then its items in their order, each
//! as the follower told it, so that its pictures and what ran in it are
//! found again too.

use crate::chat::drive::Event;
use crate::chat::drive::claude::tools::learns;
use crate::chat::js::J;
use std::collections::HashMap;
use std::path::Path;

/// The most kept of one conversation, in bytes: the oldest is left out.
const MOST: usize = 64 << 20;
/// The note that says so, by this id; and the one of a follower that read
/// no more, which sends to a Terminal that shows nothing of it now.
pub const LEFT_OUT: &str = "asleep-left-out";
pub const EARLIER: &str = "note-earlier";

/// What stands of a conversation after all its follower told.
#[derive(Debug, Default)]
pub struct Whole {
    /// The state, each part as it was told last.
    pub state: J,
    items: Vec<Option<J>>,
    at: HashMap<String, usize>,
}

impl Whole {
    /// Takes in what was told. What is of no item and no state comes back.
    pub fn take(&mut self, event: Event) -> Option<Event> {
        match event {
            Event::Set(item) => {
                let id = item.str("id").unwrap_or_default().to_owned();
                match self.at.get(&id) {
                    Some(&at) => self.items[at] = Some(item),
                    None => {
                        self.at.insert(id, self.items.len());
                        self.items.push(Some(item));
                    }
                }
            }
            Event::Grow { id, field, text } => {
                if let Some(item) = self.at.get(&id).and_then(|&at| self.items[at].as_mut()) {
                    let grown = item.str(field).unwrap_or_default().to_owned() + &text;
                    item.set(field, grown);
                }
            }
            Event::Agent { step, more } => {
                if let Some(item) = self.at.get(&step).and_then(|&at| self.items[at].as_mut()) {
                    learns(item, more);
                }
            }
            Event::Gone(ids) => ids.iter().filter_map(|id| self.at.remove(id)).for_each(|at| self.items[at] = None),
            Event::Waits(id, waits) => {
                if let Some(item) = self.at.get(&id).and_then(|&at| self.items[at].as_mut()) {
                    if waits { item.set("unread", true) } else { drop(item.remove("unread")) }
                }
            }
            // After all that was told before it, and in no turn.
            Event::Begins { id, .. } => {
                if let Some(mut item) = self.at.get(&id).and_then(|&at| self.items[at].take()) {
                    item.remove("turn");
                    item.remove("unread");
                    self.at.insert(id, self.items.len());
                    self.items.push(Some(item));
                }
            }
            Event::State(change) => merge(&mut self.state, &change),
            other => return Some(other),
        }
        None
    }

    pub fn items(self) -> Vec<J> {
        self.items.into_iter().flatten().collect()
    }
}

/// Takes a `change` of the state into it: a null takes a part back, and that
/// the plan stops the turn that runs is of that turn alone.
pub fn merge(state: &mut J, change: &J) {
    if !matches!(state, J::Obj(_)) {
        *state = J::obj();
    }
    for (key, value) in change.members().iter().filter(|(key, _)| key != "usedUp") {
        match value {
            J::Null => drop(state.remove(key)),
            value => state.set(key, value.clone()),
        }
    }
}

/// Keeps what a follower `told` of a conversation at `path`, whole or not at
/// all, for its owner alone.
pub fn keep(path: &Path, told: Vec<Event>) -> Result<(), String> {
    let mut whole = Whole::default();
    for event in told {
        whole.take(event);
    }
    let head = J::obj().with("conversation", 1u64).with("state", std::mem::take(&mut whole.state));
    crate::chat::unsent::place_whole(path, &lines(&head, whole.items(), MOST))
}

/// The file of `items` after its `head`: at most `most` bytes of them, from
/// the newest on, with a note where the first are left out.
fn lines(head: &J, items: Vec<J>, most: usize) -> String {
    let (mut lines, mut size, mut cut) = (Vec::new(), 0, false);
    for item in items.into_iter().rev() {
        let line = item.text();
        size += line.len() + 1;
        cut = size > most || item.str("id") == Some(EARLIER);
        if cut {
            break;
        }
        lines.push(line);
    }
    if cut {
        lines.push(left_out("What was said before this is left out while it sleeps.").text());
    }
    lines.push(head.text());
    lines.reverse();
    lines.join("\n") + "\n"
}

/// The note over a conversation whose first items are left out.
pub fn left_out(words: &str) -> J {
    J::obj().with("id", LEFT_OUT).with("kind", "note").with("tone", "plain").with("text", words)
}

/// The conversation kept at `path`: how its chat stood, and its items. None
/// where it was not kept, or cannot be read.
pub fn read(path: &Path) -> Option<(J, Vec<J>)> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut lines = text.lines().filter_map(J::parse);
    let head = lines.next().filter(|head| head.num("conversation") == Some(1.0))?;
    Some((head.get("state").cloned().unwrap_or_default(), lines.filter(|item| item.str("id").is_some()).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, text: &str) -> J {
        J::obj().with("id", id).with("kind", "text").with("text", text)
    }

    #[test]
    fn what_is_kept_is_what_stands_after_all_that_was_told() {
        let path = std::env::temp_dir().join(format!("ms-whole-{}.json", std::process::id()));
        let state = |text: &str| Event::State(J::parse(text).unwrap());
        let told = vec![
            Event::Session("s1".into()),
            Event::Set(item("a", "one")),
            Event::Set(item("b", "two")),
            Event::Set(item("c", "three")),
            state(r#"{"phase":"working","going":"back"}"#),
            // Told again in its place, grown, and gone.
            Event::Set(item("a", "One")),
            Event::Grow { id: "c".into(), field: "text", text: " and four".into() },
            Event::Gone(vec!["b".into()]),
            state(r#"{"phase":"quiet","going":null,"usedUp":true}"#),
        ];
        keep(&path, told).unwrap();
        let (state, items) = read(&path).unwrap();
        assert_eq!(state.text(), r#"{"phase":"quiet"}"#);
        assert_eq!(items, [item("a", "One"), item("c", "three and four")]);
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        // Cut short, or another file, it is none.
        std::fs::write(&path, "{\"id\":\"a\"}\n").unwrap();
        assert!(read(&path).is_none());
        std::fs::remove_file(&path).unwrap();
        assert!(read(&path).is_none());
    }

    #[test]
    fn of_a_conversation_too_long_to_keep_the_newest_is_kept_under_a_line_that_says_so() {
        let items: Vec<J> = (0..10).map(|n| item(&format!("i{n}"), "0123456789")).collect();
        let one = items[0].text().len() + 1;
        let ids = |text: &str| text.lines().skip(1).map(|line| J::parse(line).unwrap().str("id").unwrap().to_owned()).collect::<Vec<_>>();
        assert_eq!(ids(&lines(&J::obj(), items.clone(), one * 10)).len(), 10);
        assert_eq!(ids(&lines(&J::obj(), items.clone(), one * 3 + 1)), [LEFT_OUT, "i7", "i8", "i9"]);
        // Nor does it send to the Terminal, which shows none of it now.
        assert_eq!(ids(&lines(&J::obj(), [item(EARLIER, "In the Terminal."), items[9].clone()].into(), MOST)), [LEFT_OUT, "i9"]);
    }
}

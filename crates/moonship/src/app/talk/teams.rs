//! The sub-agents at work in conversations whose rows show them: who they are
//! and what each does now, read from the program of their chat for as long as
//! the person wants them in the list, whatever is in front.

use super::line::{Heard, Line};
use crate::app::connection::Connection;
use crate::chat::js::J;
use desktop::window::View;

/// A sub-agent at work, as its row says it: by its step in the chat, what it
/// was given, and what it does now.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Member {
    pub step: String,
    pub name: String,
    pub does: String,
}

/// Those of one conversation.
struct Team {
    route: Connection,
    terminal: u32,
    line: Line,
    known: Known,
}

/// What was told of them, in the order they began in.
#[derive(Default)]
struct Known {
    epoch: String,
    n: u64,
    works: Vec<(f64, Member)>,
}

impl Known {
    /// Takes in a line of the program: whether that is another row.
    fn hear(&mut self, line: &J) -> bool {
        let before = self.works.clone();
        if line.get("hello").is_some() {
            let epoch = line.str("epoch").unwrap_or_default();
            if self.epoch != epoch {
                *self = Known { epoch: epoch.to_owned(), ..Known::default() };
            }
        }
        for item in line.arr("set") {
            let id = item.str("id").unwrap_or_default();
            self.works.retain(|(_, member)| member.step != id);
            let works = item.str("kind") == Some("step") && item.str("verb") == Some("agent") && item.str("state") == Some("doing") && item.get("in").is_none();
            if !works {
                continue;
            }
            // As the chat calls it: what it is for in its agent's words, else
            // how what it was given begins.
            let given = [item.str("about"), item.str("what")].into_iter().flatten().find_map(|said| said.lines().map(str::trim).find(|line| !line.is_empty()));
            let member = Member {
                step: id.to_owned(),
                name: crate::app::text_field::visible(given.or_else(|| item.str("title")).unwrap_or("Sub-agent")),
                does: item.get("does").and_then(|does| does.str("text")).map(crate::app::text_field::visible).unwrap_or_default(),
            };
            let at = item.num("at").unwrap_or_default();
            let place = self.works.partition_point(|(other, _)| *other <= at);
            self.works.insert(place, (at, member));
        }
        for gone in line.arr("gone") {
            self.works.retain(|(_, member)| Some(member.step.as_str()) != gone.as_str());
        }
        self.n = self.n.max(line.num("n").unwrap_or_default() as u64);
        self.works != before
    }
}

/// The conversations it is read of now.
#[derive(Default)]
pub struct Teams {
    open: Vec<Team>,
}

impl Teams {
    /// Whether it reads of none.
    pub fn idle(&self) -> bool {
        self.open.is_empty()
    }

    /// Reads of those `wanted` alone, each by its computer and its Terminal and
    /// with whether its chat follows what goes on there; what was read since
    /// the window last looked. Whether any row is another.
    pub fn sync(&mut self, view: View, wanted: Vec<(Connection, u32, bool)>) -> bool {
        let before = self.open.len();
        self.open.retain(|team| wanted.iter().any(|(route, id, _)| *id == team.terminal && route.same(&team.route)));
        let mut changed = self.open.len() != before;
        for (route, terminal, follow) in wanted {
            if !self.open.iter().any(|team| team.terminal == terminal && team.route.same(&route)) {
                let line = Line::look(view, &route, terminal, follow);
                self.open.push(Team { route, terminal, line, known: Known::default() });
            }
        }
        for team in &mut self.open {
            for heard in team.line.take() {
                if let Heard::Line(line) = heard {
                    changed |= team.known.hear(&line);
                }
            }
            team.line.hold(&team.known.epoch, team.known.n);
        }
        changed
    }

    /// Those of each: its computer's name, its Terminal and who works there.
    pub fn told(&self) -> impl Iterator<Item = ((String, u32), Vec<Member>)> {
        self.open.iter().map(|team| ((team.route.name().to_owned(), team.terminal), team.known.works.iter().map(|(_, member)| member.clone()).collect()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_holds_those_at_work_in_their_order_with_what_each_does_now() {
        let mut known = Known::default();
        let mut hear = |line: &str| {
            let news = known.hear(&J::parse(line).unwrap());
            (news, known.works.iter().map(|(_, member)| format!("{} {} | {}", member.step, member.name, member.does)).collect::<Vec<_>>(), known.n)
        };
        assert_eq!(hear(r#"{"hello":1,"epoch":"one"}"#), (false, vec![], 0));
        let step = |id: &str, at: u32, more: &str| format!(r#"{{"id":"{id}","at":{at},"kind":"step","verb":"agent","title":"Asking a sub-agent","what":"\nRead {id}\nwhole","state":"doing"{more}}}"#);
        let told = format!(r#"{{"n":5,"set":[{},{},{},{{"id":"i9","at":9,"kind":"text","text":"Both read."}}]}}"#, step("a2", 4, ""), step("a1", 2, r#","does":{"text":"Reading src/main.rs","since":1}"#), step("a3", 5, r#","in":"a1""#));
        assert_eq!(hear(&told), (true, vec!["a1 Read a1 | Reading src/main.rs".to_owned(), "a2 Read a2 | ".to_owned()], 5));
        // The same again is no news, nor is what somebody says.
        assert!(!hear(&format!(r#"{{"n":6,"set":[{}]}}"#, step("a2", 4, ""))).0);
        assert!(!hear(r#"{"n":7,"grow":{"id":"i9","from":10,"text":" Now"}}"#).0);
        assert_eq!(hear(&format!(r#"{{"n":8,"set":[{}]}}"#, step("a2", 4, r#","does":{"text":"Thinking"}"#))).1[1], "a2 Read a2 | Thinking");
        // One that ended, one of a turn that was taken back; then another
        // conversation.
        let ended = step("a1", 2, "").replace("doing", "done");
        assert_eq!(hear(&format!(r#"{{"n":9,"set":[{ended}]}}"#)).1, ["a2 Read a2 | Thinking"]);
        assert_eq!(hear(r#"{"n":10,"gone":["i1"]}"#), (false, vec!["a2 Read a2 | Thinking".to_owned()], 10));
        let called = step("a2", 4, r#","about":"Read the parser""#);
        assert_eq!(hear(&format!(r#"{{"n":11,"set":[{called}]}}"#)).1, ["a2 Read the parser | "]);
        assert_eq!(hear(r#"{"hello":1,"epoch":"one"}"#).1.len(), 1);
        assert_eq!(hear(r#"{"hello":1,"epoch":"two"}"#), (true, vec![], 0));
    }
}

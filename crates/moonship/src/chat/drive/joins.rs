//! A repository that joins the project while a conversation goes on. Its
//! agent has it from the next message that begins a turn: one whose program
//! is given its folders as it starts begins anew before that message, as
//! after a rest, and Codex's server is told them with the turn. The chat says
//! so right above the message.

use super::Event;
use crate::agents::folders::Folders;
use crate::chat::js::J;

/// The member of the chat's head that keeps them.
const KEPT: &str = "repositories";

/// The repositories a conversation has, as its last message went.
#[derive(Debug, Default)]
pub struct Had {
    /// Their folders.
    folders: Vec<String>,
    /// Its agent was told of them, and the chat's head says so.
    told: bool,
}

/// What is to be said with a message, as another than the last.
#[derive(Debug, PartialEq)]
pub struct News {
    /// Those that joined since: none in a conversation that begins.
    pub joined: Folders,
    /// The chat's head, which has them all.
    head: J,
}

impl News {
    /// What the chat keeps of it, and shows right above `message`: what it
    /// `says`, with `more` behind it.
    pub fn events(self, message: &str, says: Option<String>, more: Option<&str>) -> Vec<Event> {
        let note = says.map(|says| {
            let note = J::obj().with("id", format!("repositories-{}", crate::chat::journal_id())).with("kind", "note").with("tone", "plain").with("text", says);
            Event::Above(more.into_iter().fold(note, |note, more| note.with("more", more)), message.to_owned())
        });
        note.into_iter().chain([Event::Head(self.head)]).collect()
    }
}

impl Had {
    /// Those that there are `now`, as the chat's program begins.
    pub fn new(now: &Folders) -> Had {
        Had { folders: now.paths(), told: false }
    }

    /// Those that the chat's `head` tells of, where it does: one may have
    /// joined while no program of the chat's ran.
    pub fn knows(&mut self, head: &J) {
        if head.get(KEPT).is_some() {
            *self = Had { folders: head.arr(KEPT).iter().filter_map(J::as_str).map(str::to_owned).collect(), told: true };
        }
    }

    /// The conversation turned out to have none that `lacks` holds for.
    pub fn without(&mut self, lacks: impl Fn(&str) -> bool) {
        self.folders.retain(|folder| !lacks(folder));
    }

    /// Another conversation begins, which nobody has told of any.
    pub fn anew(&mut self) {
        self.told = false;
    }

    /// As a message that begins a turn goes to an agent that has them as they
    /// are `now`: what that changes. Nothing where it is as with the last, and
    /// where the project has one.
    pub fn news(&mut self, now: &Folders) -> Option<News> {
        let all = now.paths();
        let same = all.len() == self.folders.len() && all.iter().all(|one| self.folders.contains(one));
        if same && self.told {
            return None;
        }
        let joined = now.since(&self.folders);
        self.folders = all;
        self.told = now.several();
        let head = J::obj().with(KEPT, J::Arr(self.folders.iter().map(|one| J::from(one.as_str())).collect()));
        self.told.then_some(News { joined, head })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::folders::tests::folders;

    /// What `had` says of `all`, for an agent in `/dev/web`, and the head.
    fn said(had: &mut Had, all: &[&str]) -> Option<(Option<String>, String)> {
        had.news(&folders("/dev/web", all)).map(|news| (news.joined.joined("Claude Code"), news.head.text()))
    }

    #[test]
    fn what_joined_since_the_last_message_is_said_once() {
        let mut had = Had::new(&folders("/dev/web", &["/dev/web"]));
        assert_eq!(said(&mut had, &["/dev/web"]), None, "a project with one repository");
        let both = r#"{"repositories":["/dev/web","/dev/server"]}"#;
        let joined = Some("server was added. Claude Code has it from the next message on.".to_owned());
        assert_eq!(said(&mut had, &["/dev/web", "/dev/server"]), Some((joined.clone(), both.into())));
        assert_eq!(said(&mut had, &["/dev/web", "/dev/server"]), None);
        let (more, all) = said(&mut had, &["/dev/web", "/dev/server", "/dev/docs", "/srv/api"]).unwrap();
        assert_eq!(more.unwrap(), "docs and api were added. Claude Code has them from the next message on.");
        // The next program of the chat's goes on from there; one that found
        // nothing in the head has those that are there.
        let mut next = Had::new(&folders("/dev/web", &["/dev/web", "/dev/server"]));
        next.knows(&J::parse(&all).unwrap());
        assert_eq!(said(&mut next, &["/dev/web", "/dev/server", "/dev/docs", "/srv/api"]), None);
        next.knows(&J::obj());
        // One that was taken out is no news to a person, but to its agent.
        assert_eq!(said(&mut next, &["/dev/web", "/dev/server"]), Some((None, both.into())));
        assert_eq!(said(&mut next, &["/dev/web"]), None);
        assert_eq!(said(&mut next, &["/dev/web", "/dev/server"]).unwrap().0, joined);
    }

    #[test]
    fn a_conversation_that_begins_with_several_is_told_of_them_and_the_chat_says_of_none_that_it_joined() {
        let two = ["/dev/web", "/dev/server"];
        let mut had = Had::new(&folders("/dev/web", &two));
        let told = Some((None, r#"{"repositories":["/dev/web","/dev/server"]}"#.to_owned()));
        assert_eq!(said(&mut had, &two), told);
        assert_eq!(said(&mut had, &two), None);
        had.anew();
        assert_eq!(said(&mut had, &two), told);
        // As its agent told that it has one alone.
        had.without(|folder| folder == "/dev/server");
        assert_eq!(said(&mut had, &two).unwrap().0.unwrap(), "server was added. Claude Code has it from the next message on.");
    }

    #[test]
    fn the_chat_keeps_them_and_says_it_above_the_message() {
        let news = Had::default().news(&folders("/dev/web", &["/dev/web", "/dev/server"])).unwrap();
        let mut events = news.events("m-1", Some("Said.".into()), Some("Whole.")).into_iter();
        let Some(Event::Above(note, message)) = events.next() else { panic!() };
        assert!(message == "m-1" && note.text().ends_with(r#","kind":"note","tone":"plain","text":"Said.","more":"Whole."}"#), "{}", note.text());
        assert!(matches!(events.next(), Some(Event::Head(head)) if head.arr("repositories").len() == 2) && events.next().is_none());
    }
}

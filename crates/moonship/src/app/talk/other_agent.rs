//! Another agent goes on in this same chat, and the scheduled tasks that
//! write into it (0.54). The program does both (`chat/`): the chat begins
//! anew there with all that was said and another agent under it, and what the
//! window has to ask first it asks (`window/other_agent.rs`).

use super::model::Conversation;
use super::view::{Talk, Want};
use crate::app::connection::Connection;
use crate::chat::js::J;

/// What `can` names it.
pub const AGENT: &str = "agent";
pub const TASK: &str = "task";
const REPOSITORIES: &str = "repositories";

/// What came of it, for the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// What still runs beside the chat of a Terminal ends with the agent
    /// there: the person is asked, and it is asked for once more.
    Ends { terminal: u32, to: String, name: String, ends: Vec<String> },
    /// The chat goes on in another Terminal, in the place of the one there.
    There(u32),
    /// What can be done with a scheduled task of the chat of a Terminal, under
    /// a place.
    Task(u32, crate::app::sidebar::Rect, Task),
}

/// A scheduled task that writes into the chat.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Task {
    pub id: String,
    pub name: String,
    pub when: String,
    pub paused: bool,
    pub runs: bool,
    /// What became of the last one, where that is worth a word.
    pub last: Option<&'static str>,
    pub why: String,
}

pub fn tasks(conv: &Conversation) -> Vec<Task> {
    let of = |told: &J| {
        let last = told.get("last");
        let word = match last.and_then(|last| last.str("end")).unwrap_or_default() {
            "failed" => Some("failed"),
            "missed" => Some("missed"),
            "stopped" => Some("stopped"),
            "asking" => Some("asks"),
            _ => None,
        };
        let words = |key: &str| told.str(key).unwrap_or_default().to_owned();
        Some(Task { id: told.str("id")?.to_owned(), name: words("name"), when: words("when"), paused: told.flag("paused"), runs: told.flag("runs"), last: word, why: last.and_then(|last| last.str("why")).unwrap_or_default().to_owned() })
    };
    conv.state.arr("tasks").iter().filter_map(of).collect()
}

impl Task {
    /// What stands beside its name: how it is now, else when it runs.
    pub fn says(&self) -> String {
        match (self.runs, self.paused, self.last) {
            (true, ..) => "runs now".into(),
            (_, true, _) => "paused".into(),
            (.., Some(last)) => format!("{} · {last}", self.when),
            _ => self.when.clone(),
        }
    }
}

/// The agents that have a conversation in this chat: what each is asked for
/// by, and its name.
fn had(conv: &Conversation) -> Vec<(String, String)> {
    conv.state.arr("had").iter().filter_map(|one| Some((one.str("agent")?.to_owned(), one.str("name")?.to_owned()))).collect()
}

/// Takes the answer to one of these; whether it was one, and to draw.
pub(super) fn answered(talk: &mut Talk, request: &J, answer: &J) -> Option<bool> {
    let error = answer.str("error").map(str::to_owned);
    let undo = request.str("do") == Some("act") && request.str("action") == Some("undo-agent");
    match request.str("do").unwrap_or_default() {
        AGENT => {
            let ends: Vec<String> = answer.arr("ends").iter().filter_map(J::as_str).map(str::to_owned).collect();
            match error {
                Some(_) if !ends.is_empty() && !request.flag("ends") => {
                    let text = |key: &str| request.str(key).unwrap_or_default().to_owned();
                    talk.wants.push(Want::OtherAgent(Ask::Ends { terminal: talk.terminal, to: text("to"), name: text("called"), ends }));
                }
                Some(why) => talk.composer.warning = Some(why),
                None => talk.wants.extend(answer.num("terminal").map(|there| Want::OtherAgent(Ask::There(there as u32)))),
            }
        }
        TASK => talk.composer.warning = error.or(talk.composer.warning.take()),
        _ if undo => talk.composer.warning = error.or(talk.composer.warning.take()),
        REPOSITORIES => {
            if error.is_none() {
                talk.repositories = answer.arr("repositories").iter().filter_map(|one| one.get("pull")).filter_map(|pull| Some((format!("{}", pull.num("number")? as u64), pull.str("url")?.to_owned()))).collect();
            }
        }
        _ => return None,
    }
    Some(true)
}

impl Talk {
    /// Has the agent `to`, called `name`, go on here; `ends` where the person
    /// said that what runs beside it may end.
    fn go_on_with(&mut self, to: &str, name: &str, ends: bool) {
        let mut request = J::obj().with("do", AGENT).with("to", to).with("called", name);
        if ends {
            request.set("ends", true);
        }
        self.ask(request);
    }

    /// The pull requests of the repositories it changed something in, as they
    /// are now, for the card about it.
    pub(super) fn ask_repositories(&mut self) {
        if self.conv.state.arr("can").iter().any(|can| can.as_str() == Some(REPOSITORIES)) {
            self.ask(J::obj().with("do", REPOSITORIES));
        }
    }
}

impl crate::app::talk::Talks {
    pub fn had(&self, route: &Connection, terminal: u32) -> Vec<(String, String)> {
        self.with_talk(route, terminal, |talk| had(&talk.conv)).unwrap_or_default()
    }

    /// Whether it follows its agent's own Terminal, which ends then.
    pub fn follows(&self, route: &Connection, terminal: u32) -> bool {
        self.with_talk(route, terminal, |talk| talk.conv.state.flag("follows")).unwrap_or_default()
    }

    pub fn go_on_with(&mut self, route: &Connection, terminal: u32, to: &str, name: &str, ends: bool) {
        if let Some(talk) = self.talk_mut(route, terminal) {
            talk.go_on_with(to, name, ends);
        }
    }

    /// Pauses a scheduled task of it, has it go on or run now, or takes it
    /// away.
    pub fn task(&mut self, route: &Connection, terminal: u32, id: &str, act: &str) {
        if let Some(talk) = self.talk_mut(route, terminal) {
            talk.ask(J::obj().with("do", TASK).with("id", id).with("act", act));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conv(state: &str) -> Conversation {
        let mut conv = Conversation::default();
        conv.apply(&J::parse(&format!(r#"{{"state":{state}}}"#)).unwrap());
        conv
    }

    #[test]
    fn a_task_of_the_chat_says_when_it_runs_and_what_became_of_it() {
        let told = conv(r#"{"tasks":[{"id":"a","name":"Morning numbers","when":"Every weekday at 09:00","last":{"at":1,"end":"done"}},{"id":"b","name":"Tidy","when":"Every hour","last":{"at":1,"end":"failed","why":"No plan left"}},{"id":"c","name":"Watch","when":"Every hour","paused":true},{"id":"d","name":"Now","when":"Every hour","runs":true}]}"#);
        assert_eq!(tasks(&told).iter().map(Task::says).collect::<Vec<_>>(), ["Every weekday at 09:00", "Every hour · failed", "paused", "runs now"]);
        assert!(tasks(&conv("{}")).is_empty());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn another_agent_is_asked_for_and_what_ends_with_the_one_there_is_asked_first() {
        use super::super::asking::tests::heard::{chat, hears};
        let mut talk = chat();
        hears(&mut talk, &[r#"{"state":{"can":["agent"],"had":[{"agent":"claude@work","name":"Work"}]}}"#.into()]);
        assert_eq!(had(&talk.conv), [("claude@work".to_owned(), "Work".to_owned())]);
        talk.go_on_with("codex", "Codex", false);
        let key = talk.asked.last().unwrap().0.clone();
        hears(&mut talk, &[format!(r#"{{"re":"{key}","error":"This would end: npm run dev.","ends":["npm run dev"]}}"#)]);
        assert!(matches!(&talk.wants[..], [Want::OtherAgent(Ask::Ends { terminal: 1, to, name, ends })] if to == "codex" && name == "Codex" && ends.len() == 1), "{:?}", talk.wants);
        talk.go_on_with("codex", "Codex", true);
        let (key, asked) = talk.asked.last().unwrap().clone();
        assert!(asked.flag("ends"));
        hears(&mut talk, &[format!(r#"{{"re":"{key}","ok":true,"agent":"codex","name":"Codex","terminal":12}}"#)]);
        assert!(matches!(talk.wants.last(), Some(Want::OtherAgent(Ask::There(12)))));
        talk.go_on_with("codex", "Codex", false);
        let key = talk.asked.last().unwrap().0.clone();
        hears(&mut talk, &[format!(r#"{{"re":"{key}","error":"It works now. Stop it first."}}"#)]);
        assert_eq!(talk.composer.warning.as_deref(), Some("It works now. Stop it first."));
    }
}

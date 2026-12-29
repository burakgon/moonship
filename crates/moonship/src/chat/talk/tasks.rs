//! The scheduled tasks that write into this conversation (0.54): when the next
//! one comes and how the last one went, and what a person does with one here.
//! They are looked up beside the program's loop, and only while somebody looks
//! at the chat.

use super::{Duration, Instant, J, Talk};
use crate::tasks::{self, run, schedule, store};
use std::sync::mpsc::{self, Receiver, TryRecvError};

/// How often they are looked up.
const OFTEN: Duration = Duration::from_secs(3);
/// So long a change of one may take.
const PATIENCE: Duration = Duration::from_secs(20);
pub(super) const GONE: &str = "This task is gone.";

#[derive(Debug, Default)]
pub(super) struct Tasks {
    /// As clients are told of them.
    told: Vec<J>,
    looking: Option<Receiver<Vec<J>>>,
    due: Option<Instant>,
    here: bool,
}

/// Those of `book` that go to the conversation `id` of `agent`, as clients are
/// told of them.
fn of(book: &store::Book, agent: &str, id: &str, now: i64) -> Vec<J> {
    let goes_here = |task: &&store::Task| matches!(&task.place, store::Place::Conversation { agent: a, id: i, .. } if a == agent && i == id);
    book.tasks.iter().filter(goes_here).map(|task| told(task, store::history(&task.id).last(), run::running(&task.id), now)).collect()
}

fn told(task: &store::Task, last: Option<&store::Run>, runs: bool, now: i64) -> J {
    let ms = |seconds: i64| (seconds * 1000) as f64;
    let mut told = J::obj().with("id", task.id.as_str()).with("name", task.name.as_str()).with("when", task.when.words(&schedule::Local, now));
    if let Some(next) = task.next(&schedule::Local) {
        told.set("next", ms(next));
    }
    if !task.on {
        told.set("paused", true);
    }
    if runs || task.now != 0 {
        told.set("runs", true);
    }
    if let Some(last) = last {
        let mut run = J::obj().with("at", ms(if last.ended > 0 { last.ended } else { last.began })).with("end", last.end.word());
        if !last.why.is_empty() {
            run.set("why", last.why.as_str());
        }
        told.set("last", run);
    }
    told
}

impl Talk {
    /// So many clients look at the chat.
    pub fn tasks_for(&mut self, clients: usize) {
        if !std::mem::replace(&mut self.tasks.here, clients > 0) && clients > 0 {
            self.tasks.due = Some(Instant::now());
        }
    }

    /// Looks them up where it is time to, and takes in what was found.
    pub fn looks_at_tasks(&mut self) {
        if let Some(looking) = &self.tasks.looking {
            match looking.try_recv() {
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {}
                Ok(told) => self.tasks.told = told,
            }
            self.tasks.looking = None;
        }
        // What a test has reads no tasks of the computer it runs on.
        if self.helper || !self.tasks.here || cfg!(test) || !self.tasks.due.is_some_and(|due| Instant::now() >= due) {
            return;
        }
        self.tasks.due = Some(Instant::now() + OFTEN);
        let member = |key: &str| self.head.str(key).filter(|word| !word.is_empty()).map(str::to_owned);
        let (Some(agent), Some(session)) = (member("agent"), member("session")) else {
            self.tasks.told.clear();
            return;
        };
        let (tell, looking) = mpsc::channel();
        let look = move || drop(tell.send(of(&store::read(), &agent, &session, run::now())));
        if std::thread::Builder::new().name("chat-tasks".into()).spawn(look).is_ok() {
            self.tasks.looking = Some(looking);
        }
    }

    pub(super) fn tasks_wake(&self) -> Option<Instant> {
        let looking = self.tasks.looking.as_ref().map(|_| Instant::now() + Duration::from_millis(50));
        looking.or(self.tasks.due.filter(|_| self.tasks.here && !self.helper))
    }

    pub(super) fn tell_tasks(&self, state: &mut J) {
        if !self.tasks.told.is_empty() {
            state.set("tasks", J::Arr(self.tasks.told.clone()));
        }
    }

    /// `{"do":"task","id":…,"act":"pause"}`: answered once it is done. Only a
    /// person comes here, and only to a task of this conversation.
    pub(super) fn acts_on_task(&mut self, key: &str, request: &J) -> Option<Result<J, String>> {
        let id = request.str("id").unwrap_or_default();
        let Some(task) = self.tasks.told.iter().find(|task| task.str("id") == Some(id)) else { return Some(Err(GONE.into())) };
        let Some(verb) = ["pause", "resume", "run", "remove"].into_iter().find(|verb| request.str("act") == Some(verb)) else {
            return Some(Err("Say what to do with the task: pause, resume, run or remove.".into()));
        };
        let id = task.str("id").unwrap_or_default().to_owned();
        self.later.long("task", key, PATIENCE, move || {
            if store::read().find(&id).is_none() {
                return Err(GONE.into());
            }
            tasks::by_person(verb, &id).map(|_| J::obj())
        });
        self.tasks.due = Some(Instant::now() + Duration::from_millis(300));
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_conversation_tells_the_tasks_that_write_into_it_and_no_others() {
        let task = |id: &str, agent: &str, session: &str| {
            let mut task = store::Task::new(id.into(), 1_700_000_000);
            task.name = "Morning numbers".into();
            task.place = store::Place::Conversation { agent: agent.into(), id: session.into(), folder: "/work/orbit".into(), title: String::new() };
            task.when = schedule::When::Once { at: 1_700_003_600 };
            task.on = true;
            task
        };
        let mut book = store::Book::default();
        book.tasks = vec![task("a1", "claude", "s1"), task("b2", "codex", "s1"), task("c3", "claude", "s2")];
        let told_here = of(&book, "claude", "s1", 1_700_000_000);
        assert_eq!(told_here.iter().filter_map(|task| task.str("id")).collect::<Vec<_>>(), ["a1"]);
        assert_eq!(told_here[0].num("next"), Some(1_700_003_600_000.0));
        assert!(!told_here[0].flag("paused") && told_here[0].get("last").is_none());
        let mut paused = book.tasks[0].clone();
        paused.on = false;
        let mut last = store::Run::new(1, "clock", 1_699_999_000);
        (last.ended, last.end, last.why) = (1_699_999_060, store::End::Failed, "The agent did not start.".into());
        let told = told(&paused, Some(&last), true, 1_700_000_000);
        assert_eq!((told.flag("paused"), told.flag("runs"), told.get("next")), (true, true, None));
        assert_eq!(told.get("last").unwrap().text(), r#"{"at":1699999060000,"end":"failed","why":"The agent did not start."}"#);
    }
}

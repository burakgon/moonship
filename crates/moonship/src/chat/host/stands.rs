//! What the row of this chat says in every list beside how its agent goes:
//! that words stand in its field which were never sent, and how many of its
//! sub-agents are at work. This computer's Core is told as it changes, one
//! after the other so that the last one counts, by a thread: the chat waits on
//! nothing.
use super::wrote;
use crate::rows::Stands;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// How long a program that ends waits for its last word to be told.
const LAST: Duration = Duration::from_millis(500);

/// What is to be told next, and whether a thread tells.
#[derive(Default)]
struct Due {
    stands: Option<Stands>,
    telling: bool,
}

#[derive(Default)]
pub struct Teller {
    told: Option<Stands>,
    due: Arc<(Mutex<Due>, Condvar)>,
}

impl Teller {
    /// Tells it of the Terminal the chat with its socket at `path` is in, or
    /// follows, where it is another than before: also the first time, as a
    /// program before this one may have left something else.
    pub fn tell(&mut self, path: &Path, stands: Stands) {
        if self.told.replace(stands) != Some(stands) {
            self.say(path, stands, wrote::ask);
        }
    }

    /// The same as this program ends.
    pub fn last(&mut self, path: &Path, stands: Stands) {
        self.tell(path, stands);
        let (due, done) = &*self.due;
        drop(done.wait_timeout_while(lock(due), LAST, |due| due.telling));
    }

    fn say(&self, path: &Path, stands: Stands, ask: impl Fn(Vec<String>) + Send + 'static) {
        let Some(terminal) = wrote::terminal(path) else { return };
        let mut due = lock(&self.due.0);
        due.stands = Some(stands);
        if due.telling {
            return;
        }
        let shared = self.due.clone();
        let tells = move || {
            loop {
                let next = {
                    let mut due = lock(&shared.0);
                    let next = due.stands.take();
                    due.telling = next.is_some();
                    next
                };
                let Some(stands) = next else { return shared.1.notify_all() };
                ask(["chat".to_owned(), terminal.to_string()].into_iter().chain(stands.words()).collect());
            }
        };
        due.telling = std::thread::Builder::new().name("stands".into()).spawn(tells).is_ok();
    }
}

fn lock(due: &Mutex<Due>) -> MutexGuard<'_, Due> {
    due.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn what_changes_while_it_is_told_is_told_after_it_and_only_the_last_of_that() {
        let teller = Teller::default();
        let (told, heard) = mpsc::channel();
        let (go, goes) = mpsc::channel::<()>();
        let goes = Mutex::new(goes);
        let ask = Arc::new(move |words: Vec<String>| {
            told.send(words.join(" ")).unwrap();
            goes.lock().unwrap().recv().unwrap();
        });
        let say = |draft, agents| {
            let ask = ask.clone();
            teller.say(Path::new("/run/chat/14.sock"), Stands { draft, agents }, move |words| ask(words));
        };
        say(true, 0);
        assert_eq!(heard.recv().unwrap(), "chat 14 draft");
        say(true, 1);
        say(false, 2);
        say(false, 3);
        go.send(()).unwrap();
        assert_eq!(heard.recv().unwrap(), "chat 14 agents=3");
        go.send(()).unwrap();
        // It has nothing more to tell, and tells again once there is.
        let (due, done) = &*teller.due;
        drop(done.wait_while(lock(due), |due| due.telling).unwrap());
        assert!(heard.try_recv().is_err());
        say(false, 0);
        assert_eq!(heard.recv().unwrap(), "chat 14");
        go.send(()).unwrap();
    }

    #[test]
    fn a_chat_in_no_terminal_tells_nobody() {
        let teller = Teller::default();
        teller.say(Path::new("/run/chat/00112233445566778899aabbccddeeff.sock"), Stands { draft: true, agents: 0 }, |_| panic!("nobody is there to be told"));
        assert!(!lock(&teller.due.0).telling);
    }
}

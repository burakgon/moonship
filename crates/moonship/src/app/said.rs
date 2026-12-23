//! Conversations found by what was said in them, as their computer tells
//! (`projects conversations --with`): asked a moment after typing rests,
//! asked again while the computer has more of them to read, and the answer
//! of words no longer typed never shown.
use super::connection::Connection;
use super::conversations::{self, Conversation};
use super::looked::Looked;
use crate::chat::js::J;
use desktop::window::View;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

/// How long typing rests before the computer is asked.
const REST: Duration = Duration::from_millis(180);
/// The fewest characters looked for.
const FEWEST: usize = 2;
/// The most conversations found shown: the computer is asked no further.
const MOST: usize = 200;
/// How often in a row it may answer that it read no further before it is
/// asked no more: one that had to list them first has the list the next time.
const STUCK: u8 = 2;

/// A message that has the words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    /// The person's, or the agent's.
    pub you: bool,
    /// Which message of the conversation, from 0.
    pub at: usize,
    pub line: String,
    pub spots: Vec<(usize, usize)>,
}

/// Where in a conversation Search leads: what its find bar looks for, and
/// what stands before it on its line there and from it on, as far as that is
/// known: by them a chat knows which of its matches it is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub words: String,
    pub before: String,
    pub on: String,
}

impl Hit {
    /// Where its conversation opens: at the longest of the words found in
    /// it, or at `term` where none are told.
    pub fn place(&self, term: &str) -> Place {
        // What parts a line that a chat shows otherwise than it is written,
        // as a link or a table's cells, or that is not all of it.
        const MARKS: [char; 9] = ['…', '[', ']', '(', ')', '<', '>', '|', '\\'];
        let Some(&(at, end)) = self.spots.iter().rev().max_by_key(|&&(at, end)| self.line[at..end].chars().count()) else {
            return Place { words: term.to_owned(), ..Place::default() };
        };
        let rest = self.line[end..].split(MARKS).next().unwrap_or_default();
        Place {
            words: crate::letters::typed(&self.line[at..end]),
            before: self.line[..at].rsplit(MARKS).next().unwrap_or_default().to_owned(),
            on: self.line[at..end + rest.len()].to_owned(),
        }
    }
}

/// What a computer found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub talks: Vec<(Conversation, Vec<Hit>)>,
    /// How many conversations it read, of how many there are.
    pub read: usize,
    pub of: usize,
    /// Whose they are: none of a computer that does not say it yet.
    pub looked: Option<Looked>,
}

/// The question: the words, and the folders of the project where only its
/// conversations are looked through.
type Question = (String, Vec<String>);

pub struct Saying {
    route: Connection,
    asked: Option<Question>,
    pub found: Option<Found>,
    pub error: Option<String>,
    pending: Option<mpsc::Receiver<Result<String, String>>>,
    /// How often in a row it read no further.
    stuck: u8,
    newest: Arc<AtomicU64>,
}

impl Saying {
    pub fn new(route: Connection) -> Self {
        Saying { route, asked: None, found: None, error: None, pending: None, stuck: 0, newest: Arc::new(AtomicU64::new(0)) }
    }

    /// Asks for the conversations that have these words, unless they were
    /// asked for already.
    pub fn ask(&mut self, view: View, words: &str, folders: &[String]) {
        let question = (words.trim().to_owned(), folders.to_vec());
        if self.asked.as_ref() == Some(&question) {
            return;
        }
        let changed = self.asked.as_ref().is_none_or(|(asked, _)| *asked != question.0);
        self.asked = Some(question.clone());
        (self.error, self.stuck) = (None, 0);
        if changed {
            self.found = None;
        }
        self.found = None;
        if question.0.chars().count() < FEWEST {
            self.newest.fetch_add(1, Ordering::Relaxed);
            self.pending = None;
            return;
        }
        self.send(view, question, 0, REST);
    }

    fn send(&mut self, view: View, (words, folders): Question, from: usize, rest: Duration) {
        let mine = self.newest.fetch_add(1, Ordering::Relaxed) + 1;
        let mut args = vec!["conversations".to_owned(), "--with".to_owned(), words];
        for folder in folders {
            args.extend(["--in".to_owned(), folder]);
        }
        if from > 0 {
            args.extend(["--from".to_owned(), from.to_string()]);
        }
        let (tx, rx) = mpsc::channel();
        let (route, waker, newest) = (self.route.clone(), view.waker(), self.newest.clone());
        let asked = std::thread::Builder::new().name("conversations-said".into()).spawn(move || {
            std::thread::sleep(rest);
            if newest.load(Ordering::Relaxed) != mine {
                return;
            }
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let answer = super::projects::request(&route, &args);
            if newest.load(Ordering::Relaxed) == mine && tx.send(answer).is_ok() {
                waker.wake();
            }
        });
        self.pending = asked.is_ok().then_some(rx);
    }

    /// Takes the answer, if it came; asks again where the computer has more
    /// to read. Whether anything changed.
    pub fn poll(&mut self, view: View) -> bool {
        let Some(pending) = &self.pending else { return false };
        let answer = match pending.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.pending = None;
                return false;
            }
            Ok(answer) => answer,
        };
        self.pending = None;
        match answer {
            Ok(body) => match read(&body) {
                Some(found) => {
                    if let (Some(from), Some(question)) = (self.take(found), self.asked.clone()) {
                        self.send(view, question, from, Duration::ZERO);
                    }
                }
                None => self.error = Some("The conversations found could not be read.".into()),
            },
            Err(why) if why == crate::projects::UNKNOWN => self.error = Some(older(&self.route)),
            Err(why) => self.error = Some(why),
        }
        true
    }

    /// Takes in what it found after what it had; from where it is asked on,
    /// where it has more to read.
    fn take(&mut self, mut found: Found) -> Option<usize> {
        let before = self.found.as_ref().map_or(0, |was| was.read);
        // Further down the list: what came before stays, and one that moved
        // down as another was used is not told twice.
        if let Some(was) = self.found.take() {
            found.talks.retain(|(c, _)| !was.talks.iter().any(|(had, _)| had.agent == c.agent && had.id == c.id));
            found.talks.splice(0..0, was.talks);
            // What could not be read before was not searched.
            if let (Some(now), Some(was)) = (&mut found.looked, was.looked.filter(|_| before > 0)) {
                now.whole.retain(|agent| was.whole.contains(agent));
            }
        }
        self.stuck = if found.read > before { 0 } else { self.stuck + 1 };
        let from = (found.read < found.of && found.talks.len() < MOST && self.stuck < STUCK).then_some(found.read);
        self.found = Some(found);
        from
    }

    /// How many conversations it read of how many, where it ended before the
    /// last of them: not for having found as many as are shown.
    pub fn short(&self) -> Option<(usize, usize)> {
        let found = self.found.as_ref().filter(|found| found.read < found.of && found.talks.len() < MOST)?;
        self.pending.is_none().then_some((found.read, found.of))
    }

    /// The computer it asks.
    pub fn route(&self) -> &Connection {
        &self.route
    }

    /// Asked, and not answered yet, or reading on.
    pub fn waits(&self) -> bool {
        self.pending.is_some()
    }

    /// What it says of how far it read, while it is not all.
    pub fn reading(&self) -> Option<String> {
        let found = self.found.as_ref()?;
        (found.read < found.of && self.pending.is_some()).then(|| format!("Read {} of {} conversations…", found.read, found.of))
    }
}

fn older(route: &Connection) -> String {
    match route.name() {
        "local" => "Update Moonship on this computer to find what was said in its conversations.".into(),
        name => format!("Update Moonship on {name} to find what was said in its conversations."),
    }
}

/// An answer, as many of its conversations as are whole.
pub fn read(body: &str) -> Option<Found> {
    let told = J::parse(body)?;
    (told.num("version") == Some(1.0)).then_some(())?;
    let count = |key| told.num(key).filter(|n| n.is_finite() && *n >= 0.).map(|n| n as usize);
    let talks = told
        .arr("conversations")
        .iter()
        .filter_map(|row| {
            let conversation = conversations::row(row)?;
            let hits = row
                .arr("hits")
                .iter()
                .filter_map(|hit| {
                    let line = hit.str("line")?.to_owned();
                    if line.chars().any(char::is_control) {
                        return None;
                    }
                    let spots = hit
                        .arr("spots")
                        .iter()
                        .filter_map(|spot| match spot.as_arr() {
                            [at, end] => {
                                let (at, end) = (at.as_num()? as usize, end.as_num()? as usize);
                                (at < end && end <= line.len() && line.is_char_boundary(at) && line.is_char_boundary(end)).then_some((at, end))
                            }
                            _ => None,
                        })
                        .collect();
                    Some(Hit { you: hit.flag("you"), at: hit.num("at").map_or(0, |n| n.max(0.) as usize), line, spots })
                })
                .collect::<Vec<_>>();
            (!hits.is_empty()).then_some((conversation, hits))
        })
        .collect();
    Some(Found { talks, read: count("read")?, of: count("of")?, looked: Looked::read(&told) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_read_with_its_hits_and_what_is_not_whole_is_left_out() {
        let body = r#"{"version":1,"read":2,"of":5,"conversations":[{"agent":"claude","id":"a","title":"Flaky bridge","folder":"/o","used":5,"hits":[{"you":false,"at":1,"line":"the socket closes","spots":[[4,10],[4,99]]}]},{"agent":"codex","id":"b","title":"No hits","folder":"/o","used":4,"hits":[]},{"agent":"codex","title":"no id","folder":"/o","used":3,"hits":[{"you":true,"at":0,"line":"x","spots":[]}]}]}"#;
        let found = read(body).unwrap_or_default();
        assert_eq!((found.read, found.of, found.talks.len()), (2, 5, 1));
        assert_eq!(found.talks[0].1, [Hit { you: false, at: 1, line: "the socket closes".into(), spots: vec![(4, 10)] }]);
        assert_eq!(read(r#"{"version":2,"read":0,"of":0,"conversations":[]}"#), None);
    }

    #[test]
    fn a_message_is_known_in_its_chat_by_what_stands_about_the_words_found() {
        let place = |line: &str, words: &[&str]| {
            let spots = words.iter().map(|word| line.find(word).map(|at| (at, at + word.len())).unwrap()).collect();
            let place = Hit { you: true, at: 0, line: line.into(), spots }.place("term");
            [place.words, place.before, place.on]
        };
        assert_eq!(place("Add Jitter, so that they do not come at once", &["Jitter"]), ["jitter", "Add ", "Jitter, so that they do not come at once"]);
        // The longest of several.
        assert_eq!(place("a retry with jitter", &["retry", "jitter"]), ["jitter", "a retry with ", "jitter"]);
        // Cut short, and beside what a chat shows otherwise than it is
        // written: a link, a table's cells.
        assert_eq!(place("…one that has jitter in it…", &["jitter"]), ["jitter", "one that has ", "jitter in it"]);
        assert_eq!(place("See [the docs](https://x) on jitter (first)", &["jitter"]), ["jitter", " on ", "jitter "]);
        assert_eq!(place("| wait | **jitter** |", &["jitter"]), ["jitter", " **", "jitter** "]);
        assert_eq!(place("no spots", &[]), ["term", "", ""]);
    }

    /// A computer that had to list its conversations first may have read none
    /// of them by the end of an ask, and one that is busy no further: it is
    /// asked again from there. Where that brings nothing either, it is asked
    /// no more, and what it read of how many is known.
    #[test]
    fn a_computer_that_got_no_further_is_asked_once_more_before_that_is_its_end() {
        let looked = |whole: &[&str]| Some(Looked { whole: whole.iter().map(|agent| (*agent).to_owned()).collect(), ..Looked::default() });
        let answer = |read: usize, looked: Option<Looked>| Found { talks: Vec::new(), read, of: 90, looked };
        let mut saying = Saying::new(Connection::default());
        assert_eq!((saying.take(answer(0, looked(&["Codex"]))), saying.take(answer(40, looked(&["Codex", "OpenCode"])))), (Some(0), Some(40)));
        // Nothing was read before OpenCode's could be: all of it was.
        assert_eq!(saying.found.as_ref().unwrap().looked, looked(&["Codex", "OpenCode"]));
        assert_eq!((saying.take(answer(40, None)), saying.take(answer(70, None)), saying.take(answer(90, None)), saying.short()), (Some(40), Some(70), None, None));
        // Twice from the same place, and no more.
        for from in [0, 40] {
            let mut saying = Saying::new(Connection::default());
            if from > 0 {
                assert_eq!(saying.take(answer(from, None)), Some(from));
            }
            assert_eq!((saying.take(answer(from, None)), saying.take(answer(from, None)), saying.short()), (Some(from), None, Some((from, 90))));
        }
        // One that found as many as are shown ends for that.
        let row = |id: usize| (conversations::row(&J::parse(&format!(r#"{{"agent":"codex","id":"c{id}","title":"T","folder":"/o","used":5}}"#)).unwrap()).unwrap(), Vec::new());
        let mut saying = Saying::new(Connection::default());
        assert_eq!((saying.take(Found { talks: (0..MOST).map(row).collect(), read: 200, of: 900, looked: None }), saying.short()), (None, None));
    }
}

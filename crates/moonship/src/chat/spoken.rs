//! A chat of this computer or of another, spoken with by a program that has
//! something to do with it for as long as that takes (0.52): each answer is
//! waited for by its own key, a minute or the hours of a turn, and what the
//! state says meanwhile is heard.
use crate::sys::Waits as _;
use super::{J, Line, hello_as, journal};
use std::io::{BufRead, ErrorKind, Write};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

/// How often one that waits without an end looks up.
const LOOKS: Duration = Duration::from_secs(30);

/// Why there is no answer.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Unheard {
    /// The way to the chat is not there any more, or it said nothing in time:
    /// it may have done what it was asked.
    Lost,
    /// It does not do that, and why.
    Said(String),
}

pub(crate) struct Spoken {
    line: Line,
    /// What came of a line whose end did not come yet.
    begun: Vec<u8>,
}

impl Spoken {
    /// Speaks with the chat at the other end of `stream`, as this computer.
    pub fn with(stream: UnixStream) -> Result<Self, Unheard> {
        let by = crate::sys::host_name().unwrap_or_else(|| "this computer".into());
        hello_as(stream, 0, &by, false).map(|line| Self { line, begun: Vec::new() }).map_err(|_| Unheard::Lost)
    }

    /// Asks it, and waits for the answer to this very request until `until`, or
    /// for as long as it takes. `hears` is told each state that comes
    /// meanwhile.
    pub fn ask(&mut self, request: J, until: Option<Instant>, mut hears: impl FnMut(&J)) -> Result<J, Unheard> {
        let key = journal::new_id().map_err(Unheard::Said)?;
        self.line.writer.write_all(format!("{}\n", request.with("key", key.as_str()).text()).as_bytes()).map_err(|_| Unheard::Lost)?;
        loop {
            let told = self.next(until)?;
            if let Some(state) = told.get("state") {
                hears(state);
            }
            if told.str("re") == Some(&key) {
                return told.str("error").map_or_else(|| Ok(told.clone()), |why| Err(Unheard::Said(why.to_owned())));
            }
        }
    }

    fn next(&mut self, until: Option<Instant>) -> Result<J, Unheard> {
        loop {
            let left = until.map_or(LOOKS, |until| until.saturating_duration_since(Instant::now()).min(LOOKS));
            if left.is_zero() || self.line.reader.get_ref().reads_within(Some(left)).is_err() {
                return Err(Unheard::Lost);
            }
            // What came before the time was over stays in `begun`.
            match self.line.reader.read_until(b'\n', &mut self.begun) {
                Ok(_) if self.begun.ends_with(b"\n") => {
                    let line = std::mem::take(&mut self.begun);
                    return std::str::from_utf8(&line).ok().and_then(|line| J::parse(line.trim_end())).ok_or(Unheard::Lost);
                }
                Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => {}
                _ => return Err(Unheard::Lost),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufReader;

    /// A chat that has been greeted, and its other end.
    fn pair() -> (Spoken, UnixStream) {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let line = Line { reader: BufReader::new(ours.try_clone().unwrap()), writer: ours, hello: J::Null, items: Vec::new(), state: J::Null };
        (Spoken { line, begun: Vec::new() }, theirs)
    }

    /// The key of the request that comes there next.
    fn asked(theirs: &UnixStream) -> String {
        let mut line = String::new();
        BufReader::new(theirs).read_line(&mut line).unwrap();
        J::parse(line.trim_end()).unwrap().str("key").unwrap().to_owned()
    }

    #[test]
    fn an_answer_is_waited_for_by_its_key_also_where_it_comes_in_pieces() {
        let (mut chat, mut theirs) = pair();
        let there = std::thread::spawn(move || {
            let key = asked(&theirs);
            theirs.write_all(b"{\"state\":{\"phase\":\"working\"}}\n{\"re\":\"another\",\"ok\":true}\n{\"re\":\"").unwrap();
            std::thread::sleep(Duration::from_millis(60));
            theirs.write_all(format!("{key}\",\"ok\":true,\"at\":7}}\n").as_bytes()).unwrap();
            let key = asked(&theirs);
            theirs.write_all(format!("{{\"re\":\"{key}\",\"error\":\"It stays here.\"}}\n").as_bytes()).unwrap();
        });
        let mut heard = Vec::new();
        let told = chat.ask(J::obj().with("do", "carry"), None, |state| heard.push(state.str("phase").unwrap_or_default().to_owned())).unwrap();
        assert_eq!((told.num("at"), heard), (Some(7.0), vec!["working".to_owned()]));
        assert_eq!(chat.ask(J::obj().with("do", "carry"), None, |_| ()), Err(Unheard::Said("It stays here.".into())));
        there.join().unwrap();
        // The other end is gone.
        assert_eq!(chat.ask(J::obj().with("do", "carry"), None, |_| ()), Err(Unheard::Lost));
    }

    #[test]
    fn one_that_says_nothing_in_its_time_is_lost_and_not_said_to_have_refused() {
        let (mut chat, _theirs) = pair();
        let until = Some(Instant::now() + Duration::from_millis(30));
        assert_eq!(chat.ask(J::obj().with("do", "carry"), until, |_| ()), Err(Unheard::Lost));
    }
}

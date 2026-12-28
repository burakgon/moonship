//! One thing asked of a chat's program, whether that chat is in front, was
//! never opened here, or follows an agent in its Terminal: what it answers, or
//! why nothing came of it. What a person asks of a row of the list goes so.

use super::line::{Heard, Line};
use crate::app::connection::Connection;
use crate::chat::js::J;
use desktop::window::View;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// How long a chat that cannot be reached is tried.
const REACHED: Duration = Duration::from_secs(12);
/// Of one that is there and says nothing for as long as it was waited for.
const SILENT: &str = "Its chat did not answer.";
/// Its program goes on from before an update until the chat rests.
const OLDER: &str = "Its chat still runs an older Moonship: try again once it is at rest.";

/// What is asked, and how far that is.
struct Asked {
    key: String,
    asks: J,
    until: Instant,
    /// Given up then, unless it was reached.
    reach: Instant,
    reached: bool,
    lost: Option<String>,
}

/// What follows from a line that was heard.
#[derive(Debug, PartialEq)]
enum Then {
    Nothing,
    /// It is said now.
    Say,
    Over(Result<J, String>),
}

impl Asked {
    /// It is asked once the program has told what it holds: until then one
    /// that follows a Terminal does not know what was said. Asked again on
    /// another line it is the same by its key, and is done once.
    fn hear(&mut self, heard: Heard) -> Then {
        let line = match heard {
            Heard::Open => {
                self.reached = true;
                return Then::Nothing;
            }
            Heard::Lost(why) => {
                self.lost = Some(why);
                return Then::Nothing;
            }
            Heard::Line(line) => line,
        };
        if line.str("re") == Some(self.key.as_str()) {
            return Then::Over(match line.str("error") {
                Some(why) if why.contains("does not know") => Err(OLDER.to_owned()),
                Some(why) => Err(why.to_owned()),
                None => Ok(line),
            });
        }
        if line.flag("ready") { Then::Say } else { Then::Nothing }
    }

    /// Why nothing comes any more, once that is so.
    fn late(&mut self, now: Instant) -> Option<String> {
        let gone = !self.reached && self.lost.is_some() && now >= self.reach;
        (gone || now >= self.until).then(|| self.lost.take().unwrap_or_else(|| SILENT.to_owned()))
    }
}

pub struct Once {
    line: Line,
    asked: Asked,
}

impl Once {
    /// Asks the chat of `terminal`, or the one that follows the agent there,
    /// `asks`, which has no key yet, and waits for `longest`.
    pub fn ask(view: View, route: &Connection, terminal: u32, follow: bool, asks: J, longest: Duration) -> Once {
        static ASKED: AtomicU64 = AtomicU64::new(0);
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_nanos());
        let key = format!("o{nanos:x}-{}-{}", std::process::id(), ASKED.fetch_add(1, Ordering::Relaxed));
        let now = Instant::now();
        let line = Line::look(view, route, terminal, follow);
        for wait in [REACHED.min(longest), longest] {
            view.waker().wake_after(wait + Duration::from_millis(10));
        }
        let asks = asks.with("key", key.as_str());
        Once { line, asked: Asked { key, asks, until: now + longest, reach: now + REACHED, reached: false, lost: None } }
    }

    /// What came of it, once it is known.
    pub fn over(&mut self, now: Instant) -> Option<Result<J, String>> {
        for heard in self.line.take() {
            match self.asked.hear(heard) {
                Then::Nothing => {}
                // Lost just then, it is said on the next line.
                Then::Say => drop(self.line.say(&self.asked.asks)),
                Then::Over(result) => return Some(result),
            }
        }
        self.asked.late(now).map(Err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(now: Instant) -> Asked {
        Asked { key: "o1".into(), asks: J::obj().with("do", "name").with("key", "o1"), until: now + Duration::from_secs(60), reach: now + REACHED, reached: false, lost: None }
    }

    fn line(text: &str) -> Heard {
        Heard::Line(J::parse(text).unwrap())
    }

    #[test]
    fn it_is_asked_once_all_was_told_and_again_on_another_line() {
        let now = Instant::now();
        let mut one = asked(now);
        assert_eq!(one.hear(Heard::Open), Then::Nothing);
        assert_eq!(one.hear(line(r#"{"hello":1,"epoch":"a"}"#)), Then::Nothing);
        assert_eq!(one.hear(line(r#"{"n":3,"state":{"can":[]},"ready":true}"#)), Then::Say);
        assert_eq!(one.hear(line(r#"{"re":"another","error":"No"}"#)), Then::Nothing);
        // The line is lost before it was answered.
        assert_eq!(one.hear(Heard::Lost("The connection to the chat was lost.".into())), Then::Nothing);
        assert_eq!((one.hear(Heard::Open), one.late(now + REACHED)), (Then::Nothing, None));
        assert_eq!(one.hear(line(r#"{"n":4,"ready":true}"#)), Then::Say);
        assert_eq!(one.hear(line(r#"{"re":"o1","ok":true,"name":"Mend the parser"}"#)), Then::Over(Ok(J::parse(r#"{"re":"o1","ok":true,"name":"Mend the parser"}"#).unwrap())));
    }

    #[test]
    fn why_nothing_came_of_it_is_said_and_when() {
        let now = Instant::now();
        let mut one = asked(now);
        assert_eq!(one.hear(line(r#"{"re":"o1","error":"It has a name once something was said in it."}"#)), Then::Over(Err("It has a name once something was said in it.".into())));
        assert_eq!(one.hear(line(r#"{"re":"o1","error":"Moonship 0.50.2 does not know “name”."}"#)), Then::Over(Err(OLDER.into())));
        // One that is not reached is given up long before one that thinks.
        assert_eq!((one.late(now), one.hear(Heard::Lost("The chat’s program does not answer.".into()))), (None, Then::Nothing));
        assert_eq!(one.late(now + Duration::from_secs(3)), None);
        assert_eq!(one.late(now + REACHED).as_deref(), Some("The chat’s program does not answer."));
        let mut one = asked(now);
        one.hear(Heard::Open);
        assert_eq!((one.late(now + Duration::from_secs(59)), one.late(now + Duration::from_secs(60)).as_deref()), (None, Some(SILENT)));
    }
}

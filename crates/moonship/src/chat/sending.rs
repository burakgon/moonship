//! `moonship chat send`: a message from a command line; and with `--wait` what
//! is answered to it (0.52), for a script that goes on with that. It ends with
//! 0 once the turn of the message is done, with all that this one left running
//! and went on with, 1 where it failed, was stopped or never came to be, and 2
//! as soon as the agent asks something, which is a person's to answer.

use crate::sys::Waits as _;
use super::js::J;
use super::{Line, connect, journal, show, talk, visuals};
use std::io::{BufRead, Read, Write};
use std::time::{Duration, Instant};

const DONE: u8 = 0;
const FAILED: u8 = 1;
const ASKS: u8 = 2;

/// How long what it came to has to stand: what a turn left going, or that a
/// rule answers a question by itself, is told a moment after.
const STANDS: Duration = Duration::from_millis(700);
/// How long an agent that has the message may do nothing at all with it: one of
/// its own commands may begin no turn.
const NOTHING: Duration = Duration::from_secs(10);
/// How long a chat may be away, as one is while Moonship is updated.
const AWAY: Duration = Duration::from_secs(20);
/// How many of the last items are told as it is back.
const LAST: usize = 200;

/// `moonship chat send ID|AGENT:SESSION [--wait] [--json] TEXT|-`.
pub fn run(args: &[&str]) -> Result<u8, String> {
    let (id, how, text) = asked(args).ok_or(super::USAGE)?;
    let text = if text == "-" {
        let mut all = String::new();
        std::io::stdin().take(talk::TEXT_MAX as u64 + 1).read_to_string(&mut all).map_err(|e| e.to_string())?;
        all
    } else {
        text.to_owned()
    };
    // The Terminal of one that was named: its chat may be back under another
    // name before all is said.
    let id = &*super::by_name::terminal(id)?;
    let mut line = connect(id, 0)?;
    let request = J::obj().with("do", "send").with("text", text).with("when", "now");
    if !how.wait {
        let answer = line.ask(request)?;
        let message = answer.str("id").unwrap_or_default();
        println!("{}", if how.json { J::obj().with("id", message).text() } else { message.to_owned() });
        return Ok(DONE);
    }
    let key = journal::new_id()?;
    line.writer.write_all(format!("{}\n", request.with("key", key.as_str()).text()).as_bytes()).map_err(|e| e.to_string())?;
    let mut heard = Heard { state: line.state.clone(), ..Heard::default() };
    let came = loop {
        // It stands once nothing was said for a moment.
        let patience = heard.came().map(|_| STANDS).or(heard.rests().then_some(NOTHING));
        match next(&mut line, patience) {
            Ok(Some(told)) => heard.take(&told, &key)?,
            Ok(None) => match heard.came() {
                Some(came) => break came,
                None if heard.rests() => break Came::Done,
                None => {}
            },
            Err(why) => {
                if heard.id.is_none() {
                    return Err(why);
                }
                line = again(id).ok_or(why)?;
                heard.back(&line);
            }
        }
    };
    if how.json {
        println!("{}", heard.told(&came).text());
        return Ok(came.code());
    }
    let mut out = std::io::stdout().lock();
    for words in heard.answer(&came).iter().filter_map(|item| item.str("text")) {
        let _ = writeln!(out, "{}", visuals::line::told(words.trim_end()));
    }
    for ask in heard.asks() {
        let _ = writeln!(out, "{}", super::printed::words(&show::render(ask).unwrap_or_default()).trim_start());
    }
    if let Some(why) = heard.why(&came) {
        eprintln!("moonship: {why}");
    }
    Ok(came.code())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct How {
    wait: bool,
    json: bool,
}

/// The chat, how it is told, and the words: the last, whatever they are.
fn asked<'a>(args: &[&'a str]) -> Option<(&'a str, How, &'a str)> {
    let (text, rest) = args.split_last()?;
    let (mut how, mut id) = (How::default(), None);
    for word in rest {
        match *word {
            "--wait" => how.wait = true,
            "--json" => how.json = true,
            word if id.is_none() && !word.starts_with("--") => id = Some(word),
            _ => return None,
        }
    }
    // The words were forgotten.
    let forgot = matches!(*text, "--wait" | "--json");
    Some((id.filter(|_| !forgot)?, how, text))
}

/// The next line of the chat: none where nothing came for so long.
fn next(line: &mut Line, patience: Option<Duration>) -> Result<Option<J>, String> {
    use std::io::ErrorKind;
    if line.reader.buffer().is_empty() {
        line.reader.get_ref().reads_within(patience).map_err(|e| e.to_string())?;
        let came = line.reader.fill_buf().map(drop);
        line.reader.get_ref().reads_within(Some(Duration::from_secs(30))).map_err(|e| e.to_string())?;
        match came {
            Ok(()) => {}
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => return Ok(None),
            Err(e) => return Err(format!("the chat did not answer ({e})")),
        }
    }
    line.next().map(Some)
}

/// The same chat, where its program began anew.
fn again(id: &str) -> Option<Line> {
    let until = Instant::now() + AWAY;
    while Instant::now() < until {
        std::thread::sleep(Duration::from_millis(500));
        if let Ok(line) = connect(id, LAST) {
            return Some(line);
        }
    }
    None
}

/// What the message came to.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Came {
    Done,
    Failed,
    Stopped,
    /// The agent never got it, and why.
    NotSent(String),
    /// It may have.
    Unsure,
    /// It is in the queue, and does not go by itself.
    Waits(String),
    Asks,
}

impl Came {
    fn code(&self) -> u8 {
        match self {
            Came::Done => DONE,
            Came::Asks => ASKS,
            _ => FAILED,
        }
    }

    fn word(&self) -> &'static str {
        match self {
            Came::Done => "done",
            Came::Failed => "failed",
            Came::Stopped => "stopped",
            Came::NotSent(_) => "not-sent",
            Came::Unsure => "unsure",
            Came::Waits(_) => "waits",
            Came::Asks => "asks",
        }
    }
}

/// What was told since the message was given.
#[derive(Debug, Default)]
struct Heard {
    /// The message, once the chat has it.
    id: Option<String>,
    items: Vec<J>,
    state: J,
    taken_back: bool,
}

impl Heard {
    /// Takes in a line of the chat: an error where the chat refused the message,
    /// which was sent with `key`.
    fn take(&mut self, told: &J, key: &str) -> Result<(), String> {
        if told.str("re") == Some(key) {
            if let Some(why) = told.str("error") {
                return Err(why.to_owned());
            }
            self.id = Some(told.str("id").filter(|id| !id.is_empty()).ok_or("The chat did not say what it did with the message.")?.to_owned());
        }
        for item in told.arr("set") {
            self.put(item);
        }
        let gone: Vec<&str> = told.arr("gone").iter().filter_map(J::as_str).collect();
        self.taken_back |= self.id.as_deref().is_some_and(|id| gone.contains(&id));
        self.items.retain(|item| !item.str("id").is_some_and(|id| gone.contains(&id)));
        if let Some(state) = told.get("state") {
            self.state = state.clone();
        }
        Ok(())
    }

    /// Takes in what a chat that is back tells first.
    fn back(&mut self, line: &Line) {
        line.items.iter().for_each(|item| self.put(item));
        self.state = line.state.clone();
    }

    fn put(&mut self, item: &J) {
        // Only of these is anything told.
        if !matches!(item.str("kind"), Some("user" | "text" | "turn" | "ask" | "note")) {
            return;
        }
        match self.items.iter_mut().find(|known| known.str("id") == item.str("id")) {
            Some(known) => *known = item.clone(),
            None => self.items.push(item.clone()),
        }
    }

    fn item(&self, id: &str) -> Option<&J> {
        self.items.iter().find(|item| item.str("id") == Some(id))
    }

    /// The questions that wait for an answer.
    fn asks(&self) -> impl Iterator<Item = &J> {
        self.state.arr("asks").iter().filter_map(|id| self.item(id.as_str()?))
    }

    /// The turn that the message is in or began, and those in which the agent
    /// went on by itself with what that one left running, in their order.
    fn turns(&self) -> Vec<&J> {
        let turns = || self.items.iter().filter(|item| item.str("kind") == Some("turn"));
        let at = |item: &J| item.num("at").unwrap_or_default();
        let Some(message) = self.id.as_deref().and_then(|id| self.item(id)) else { return Vec::new() };
        let own = match message.str("turn") {
            Some(turn) => turns().find(|item| item.str("id") == Some(turn)),
            None => turns().filter(|turn| at(turn) > at(message)).min_by(|a, b| at(a).total_cmp(&at(b))),
        };
        let Some(own) = own else { return Vec::new() };
        let first = own.str("joins").or(own.str("id"));
        let mut all: Vec<&J> = turns().filter(|turn| turn.str("id") == first || turn.str("joins") == first).collect();
        all.sort_by(|a, b| at(a).total_cmp(&at(b)));
        all
    }

    /// What the message came to, as soon as it did.
    fn came(&self) -> Option<Came> {
        let message = self.item(self.id.as_deref()?);
        if self.taken_back {
            return Some(Came::NotSent("It was taken back.".into()));
        }
        let message = message?;
        if !self.state.arr("asks").is_empty() {
            return Some(Came::Asks);
        }
        match message.str("state") {
            Some("failed") => return Some(Came::NotSent(message.str("why").and_then(show::refusal).unwrap_or_default())),
            Some("unsure") => return Some(Came::Unsure),
            Some("waiting") => return self.state.str("held").map(|held| Came::Waits(if held.contains(' ') { held.to_owned() } else { String::new() })),
            _ => {}
        }
        let turns = self.turns();
        // Not over for the person either.
        if turns.iter().any(|turn| turn.get("waits").is_some()) {
            return None;
        }
        match turns.last()?.str("end")? {
            // It is read once that turn is over, and begins the next.
            "done" => (!message.flag("unread")).then_some(Came::Done),
            "stopped" => Some(Came::Stopped),
            _ => Some(Came::Failed),
        }
    }

    /// Whether the agent has it, and neither works nor began a turn for it.
    fn rests(&self) -> bool {
        let sent = self.id.as_deref().and_then(|id| self.item(id)).is_some_and(|message| message.str("state") == Some("sent") && !message.flag("unread"));
        sent && self.turns().is_empty() && self.state.str("phase") == Some("quiet")
    }

    /// What the agent said to it: once it is done the words that stay in sight
    /// of a turn, before that the last of them.
    fn answer(&self, came: &Came) -> Vec<&J> {
        let turns = self.turns();
        let after = self.id.as_deref().and_then(|id| self.item(id)?.num("at")).unwrap_or_default();
        let ours = |item: &&J| item.str("kind") == Some("text") && item.get("in").is_none() && item.num("at") > Some(after) && turns.iter().any(|turn| turn.str("id") == item.str("turn"));
        let mut words: Vec<&J> = self.items.iter().filter(ours).collect();
        words.sort_by(|a, b| a.num("at").unwrap_or_default().total_cmp(&b.num("at").unwrap_or_default()));
        let keeps = |item: &&J| turns.iter().any(|turn| turn.arr("keeps").iter().any(|kept| kept.as_str() == item.str("id")));
        let kept: Vec<&J> = words.iter().copied().filter(keeps).collect();
        if kept.is_empty() || *came != Came::Done { words.last().copied().into_iter().collect() } else { kept }
    }

    /// Why it did not come to an answer.
    fn why(&self, came: &Came) -> Option<String> {
        let more = |said: &str, why: &str| if why.is_empty() { format!("{said}.") } else { format!("{said}: {why}") };
        Some(match came {
            Came::Done | Came::Asks => return None,
            Came::Stopped => "It was stopped.".into(),
            Came::Failed => {
                let after = self.id.as_deref().and_then(|id| self.item(id)?.num("at"));
                let failed = |note: &&J| note.str("kind") == Some("note") && matches!(note.str("tone"), Some("bad" | "warn")) && note.num("at") > after;
                more("The turn failed", self.items.iter().filter(failed).filter_map(|note| note.str("text")).next_back().unwrap_or_default())
            }
            Came::NotSent(why) => more("It was not sent", why),
            Came::Unsure => "It may have arrived. Look at the conversation before you send it again.".into(),
            Came::Waits(why) => more("It waits in the conversation", why),
        })
    }

    /// The same for a program.
    fn told(&self, came: &Came) -> J {
        let words: Vec<&str> = self.answer(came).iter().filter_map(|item| item.str("text")).collect();
        let mut told = J::obj().with("id", self.id.as_deref().unwrap_or_default()).with("end", came.word()).with("text", words.join("\n\n"));
        if *came == Came::Asks {
            told.set("asks", J::Arr(self.asks().cloned().collect()));
        }
        match self.why(came) {
            Some(why) => told.with("why", why),
            None => told,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a chat tells after the message `m`, a line each, and what came of
    /// it.
    fn heard(lines: &[&str]) -> Heard {
        let mut heard = Heard { state: J::parse(r#"{"phase":"quiet"}"#).unwrap(), ..Heard::default() };
        for line in lines {
            heard.take(&J::parse(line).unwrap_or_else(|| panic!("{line}")), "k").unwrap();
        }
        heard
    }

    const GIVEN: &str = r#"{"re":"k","id":"m"}"#;
    const SENT: &str = r#"{"n":1,"set":[{"id":"m","kind":"user","at":10,"text":"Run the tests","state":"sent"}]}"#;
    const BEGAN: &str = r#"{"n":2,"set":[{"id":"t1","kind":"turn","at":11,"began":1}]}"#;

    #[test]
    fn the_words_are_the_last_of_a_command_and_what_it_is_told_by_stands_before_them() {
        let how = |wait, json| How { wait, json };
        assert_eq!(asked(&["7", "Go on"]), Some(("7", how(false, false), "Go on")));
        assert_eq!(asked(&["7", "--wait", "Go on"]), Some(("7", how(true, false), "Go on")));
        assert_eq!(asked(&["--json", "claude:3f2a9c1e", "--wait", "-"]), Some(("claude:3f2a9c1e", how(true, true), "-")));
        // Words that begin so are words.
        assert_eq!(asked(&["7", "--wait", "--all of them"]), Some(("7", how(true, false), "--all of them")));
        for wrong in [&["7"][..], &["7", "--wait"], &["7", "--json"], &["7", "8", "Go on"], &["7", "--later", "Go on"], &["--wait", "Go on"], &[]] {
            assert_eq!(asked(wrong), None, "{wrong:?}");
        }
    }

    #[test]
    fn it_is_done_once_its_turn_is_and_what_stays_of_that_is_the_answer() {
        let words = r#"{"n":3,"set":[{"id":"i1","kind":"text","at":12,"turn":"t1","text":"I run them."},{"id":"i2","kind":"text","at":14,"turn":"t1","text":"All 12 pass."},{"id":"i3","kind":"text","at":13,"turn":"t1","in":"s1","text":"A sub-agent’s."}]}"#;
        let mut told = vec![GIVEN, SENT, BEGAN, words];
        assert_eq!((heard(&told[..1]).came(), heard(&told[..2]).came(), heard(&told).came()), (None, None, None));
        // A command of the agent's own may begin no turn.
        assert_eq!((heard(&told[..1]).rests(), heard(&told[..2]).rests(), heard(&told[..3]).rests()), (false, true, false));
        told.push(r#"{"n":4,"set":[{"id":"t1","kind":"turn","at":11,"began":1,"ms":900,"end":"done","keeps":["i2"]}]}"#);
        let heard = heard(&told);
        assert_eq!((heard.came(), heard.why(&Came::Done)), (Some(Came::Done), None));
        assert_eq!(heard.told(&Came::Done).text(), r#"{"id":"m","end":"done","text":"All 12 pass."}"#);
    }

    /// One written into a turn has what is said after it for an answer, and one
    /// that was not read there waits for its own.
    #[test]
    fn one_sent_into_a_turn_is_answered_by_what_is_said_after_it() {
        let into = r#"{"n":1,"set":[{"id":"m","kind":"user","at":10,"turn":"t0","text":"And the lexer?","state":"sent","unread":true}]}"#;
        let ends = r#"{"n":3,"set":[{"id":"i1","kind":"text","at":5,"turn":"t0","text":"Before."},{"id":"i2","kind":"text","at":12,"turn":"t0","text":"It too."},{"id":"t0","kind":"turn","at":1,"end":"done","keeps":["i1","i2"]}]}"#;
        assert_eq!(heard(&[GIVEN, into, ends]).came(), None);
        let read = r#"{"n":2,"set":[{"id":"m","kind":"user","at":10,"turn":"t0","text":"And the lexer?","state":"sent"}]}"#;
        let answered = heard(&[GIVEN, into, read, ends]);
        assert_eq!((answered.came(), answered.told(&Came::Done).str("text")), (Some(Came::Done), Some("It too.")));
        let next = r#"{"n":4,"set":[{"id":"m","kind":"user","at":20,"text":"And the lexer?","state":"sent"},{"id":"t9","kind":"turn","at":21},{"id":"i9","kind":"text","at":22,"turn":"t9","text":"The lexer is fine."}]}"#;
        assert_eq!(heard(&[GIVEN, into, ends, next]).came(), None);
        let over = r#"{"n":5,"set":[{"id":"t9","kind":"turn","at":21,"end":"done"}]}"#;
        assert_eq!(heard(&[GIVEN, into, ends, next, over]).told(&Came::Done).str("text"), Some("The lexer is fine."));
    }

    /// What the turn left running is waited for, and what the agent says to
    /// that is of the answer.
    #[test]
    fn it_is_not_done_while_work_goes_on_that_the_agent_goes_on_with() {
        let ends = r#"{"n":3,"set":[{"id":"i1","kind":"text","at":12,"turn":"t1","text":"Four look."},{"id":"t1","kind":"turn","at":11,"end":"done","keeps":["i1"],"waits":{"agents":4}}]}"#;
        assert_eq!(heard(&[GIVEN, SENT, BEGAN, ends]).came(), None);
        let goes_on = r#"{"n":4,"set":[{"id":"t1","kind":"turn","at":11,"end":"done","keeps":[]},{"id":"t2","kind":"turn","at":20,"joins":"t1"}]}"#;
        assert_eq!(heard(&[GIVEN, SENT, BEGAN, ends, goes_on]).came(), None);
        let over = r#"{"n":5,"set":[{"id":"i2","kind":"text","at":21,"turn":"t2","text":"Two faults."},{"id":"t2","kind":"turn","at":20,"joins":"t1","end":"done","keeps":["i2"]}]}"#;
        let heard = heard(&[GIVEN, SENT, BEGAN, ends, goes_on, over]);
        assert_eq!((heard.came(), heard.told(&Came::Done).str("text")), (Some(Came::Done), Some("Two faults.")));
    }

    #[test]
    fn a_question_a_stop_and_a_failure_each_end_it_in_their_own_way() {
        let asks = r#"{"n":3,"set":[{"id":"a1","kind":"ask","at":12,"turn":"t1","of":"allow","title":"Run this command?","code":"make"}],"state":{"phase":"asking","asks":["a1"]}}"#;
        let asked = heard(&[GIVEN, SENT, BEGAN, asks]);
        assert_eq!((asked.came(), asked.asks().count(), Came::Asks.code()), (Some(Came::Asks), 1, 2));
        assert!(asked.told(&Came::Asks).text().starts_with(r#"{"id":"m","end":"asks","text":"","asks":[{"id":"a1","#));
        let stopped = heard(&[GIVEN, SENT, BEGAN, r#"{"n":3,"set":[{"id":"t1","kind":"turn","at":11,"end":"stopped"}]}"#]);
        assert_eq!((stopped.came(), stopped.why(&Came::Stopped).as_deref(), Came::Stopped.code()), (Some(Came::Stopped), Some("It was stopped."), 1));
        let failed = heard(&[GIVEN, SENT, BEGAN, r#"{"n":3,"set":[{"id":"n1","kind":"note","at":13,"turn":"t1","tone":"warn","text":"Claude is overloaded."},{"id":"t1","kind":"turn","at":11,"end":"failed"}]}"#]);
        assert_eq!((failed.came(), failed.why(&Came::Failed).as_deref()), (Some(Came::Failed), Some("The turn failed: Claude is overloaded.")));
    }

    #[test]
    fn one_that_never_reached_the_agent_says_why() {
        let with = |state: &str| format!(r#"{{"n":1,"set":[{{"id":"m","kind":"user","at":10,"text":"Go on",{state}}}]}}"#);
        let failed = heard(&[GIVEN, &with(r#""state":"failed","why":"It was not sent: nobody had this chat open.""#)]);
        let came = failed.came().unwrap();
        assert_eq!((failed.why(&came).as_deref(), came.code(), came.word()), (Some("It was not sent: Nobody had this chat open."), 1, "not-sent"));
        assert_eq!(heard(&[GIVEN, &with(r#""state":"unsure""#)]).came(), Some(Came::Unsure));
        // In the queue it goes by itself, or it does not.
        assert_eq!(heard(&[GIVEN, &with(r#""state":"waiting""#)]).came(), None);
        let paused = heard(&[GIVEN, &with(r#""state":"waiting""#), r#"{"n":2,"state":{"phase":"quiet","held":"Paused since you stopped it."}}"#]);
        assert_eq!(paused.why(&paused.came().unwrap()).as_deref(), Some("It waits in the conversation: Paused since you stopped it."));
        let gone = heard(&[GIVEN, &with(r#""state":"waiting""#), r#"{"n":2,"gone":["m"]}"#]);
        assert_eq!(gone.came(), Some(Came::NotSent("It was taken back.".into())));
        // The chat does not take it at all.
        assert_eq!(Heard::default().take(&J::parse(r#"{"re":"k","error":"This is too long."}"#).unwrap(), "k"), Err("This is too long.".into()));
    }
}

//! A message typed at Claude Code's prompt and the turn it begins, from the
//! moment its Return is pressed. The transcript has them only once the hooks
//! of the person's are through with the message, which can take seconds;
//! Moonship's mod tells of it at once (`extensions/claude`). Until the
//! transcript has them the chat has both ahead of it, and what that brings
//! meanwhile is of the turn before.
//!
//! They stay the items they are as the transcript has them, and go where it
//! never will: a hook kept the message back, or it was stopped before Claude
//! answered and stands in the prompt again.
use super::*;

/// What the name of an item begins with that was typed at the prompt a
/// moment ago.
const TYPED: &str = "typed-";
/// How much later than the transcript says the mod may hear that a message
/// was typed, in milliseconds: any, and one with the same words.
const APART: f64 = 100.0;
const LATE: f64 = 5_000.0;

/// Why a client's message was not sent after all.
const KEPT_BACK: &str = "A hook kept it back.";
pub const STOPPED: &str = "Stopped before Claude Code read it.";

/// The message that was typed last, while the transcript does not have it:
/// its item, when Return was pressed, and the turn it begins.
#[derive(Debug)]
pub(super) struct Typed {
    pub id: String,
    pub when: f64,
    pub turn: Turn,
}

/// The message of the person's that the transcript told last: when it was
/// typed, its words as compared, its item, and the turn it began.
#[derive(Debug)]
pub(super) struct Said {
    pub when: f64,
    pub words: String,
    pub id: String,
    pub turn: String,
}

impl Ours {
    /// Whether it is the message Claude Code has as `words`: a mark stands
    /// there for each picture whose path was among them.
    pub(super) fn is(&self, words: &str) -> bool {
        self.words == if self.files.is_empty() { spaced(&same(words)) } else { spaced(&same(&without(unmarked(words), &self.files))) }
    }

    pub(super) fn id(&self) -> &str {
        self.item.str("id").unwrap_or_default()
    }
}

impl Transcript {
    /// The person pressed Return at the prompt at `when`, on `words` and what
    /// is pasted with them, `files`, to begin a turn: that begins here.
    pub fn typed_now(&mut self, words: &str, files: &[J], when: f64) {
        let words = unpaste(words);
        let known = spaced(&same(&words));
        let has = |said: &Said| said.when >= when - if said.words == known { LATE } else { APART };
        let told = self.said.as_ref().is_some_and(has) || self.coming.as_ref().is_some_and(|typed| typed.when == when);
        if told || known.is_empty() && files.is_empty() || known.starts_with('!') {
            return;
        }
        // The one before came to nothing.
        self.never(None);
        let id = match self.meant(&words) {
            // Told by the client itself.
            Some(at) => {
                let ours = &mut self.ours[at];
                let id = ours.id().to_owned();
                if !std::mem::replace(&mut ours.sent, true) {
                    self.events.push(Event::Sent(id.clone()));
                }
                self.events.push(Event::Begins { id: id.clone(), again: false });
                id
            }
            None => {
                let id = format!("{TYPED}{when}");
                let shown = if files.is_empty() { words.as_str() } else { unmarked(&words) };
                let item = J::obj().with("id", id.as_str()).with("kind", "user").with("text", shown).with("files", J::Arr(files.to_vec())).with("state", "sent").with("by", "Terminal");
                self.events.push(Event::Set(item.clone()));
                self.ours.push(Ours { words: known, files: Vec::new(), item, sent: true, doubted: false });
                id
            }
        };
        // What the transcript has yet to tell of the turn before stands
        // before the message; that turn is over by now.
        self.flow.stands(&id, when);
        if let Some(turn) = &self.turn {
            let over = turn.item().with("end", "done").with("ms", (when - turn.began).max(0.0));
            self.set(over);
        }
        let turn = Turn { id: format!("t-{TYPED}{when}"), began: when, access: self.mode.as_deref().and_then(access_of), record: None };
        let item = self.stood(turn.item());
        self.events.push(Event::Set(item.with(WROTE, when)));
        self.coming = Some(Typed { id, when, turn });
        self.tell_flow();
    }

    /// Whether `words` are the message typed last, which the transcript does
    /// not have yet.
    pub(super) fn comes(&self, words: &str) -> bool {
        self.coming.as_ref().is_some_and(|typed| self.ours.iter().any(|ours| ours.id() == typed.id && ours.is(words)))
    }

    /// Whether Claude Code has the client's message `id`, as the transcript or
    /// the mod tells: it was told of what became of that then.
    pub fn has(&self, id: &str) -> bool {
        !self.ours.iter().any(|ours| ours.id() == id && !ours.sent)
    }

    /// Whether a turn began that the transcript does not have yet.
    pub fn ahead(&self) -> bool {
        self.coming.is_some()
    }

    /// `model` is asked to answer now, thinking as hard as `effort`: the
    /// transcript says so only once it has what it answered.
    pub fn asked_of(&mut self, model: Option<String>, effort: Option<String>) {
        // One of a larger size may have that behind its name in a request.
        let plain = |name: &str| name.split('[').next().unwrap_or_default().to_owned();
        if let Some(model) = model.filter(|model| self.model.as_deref().is_none_or(|was| plain(was) != plain(model))) {
            self.takes(&model);
            self.requested = Some(model);
        }
        self.effort = effort.or(self.effort.take());
    }

    /// The message the mod told of last, where the transcript has it now, as
    /// `words` typed at `when`: a hook may have made others of them.
    pub(super) fn came(&mut self, words: &str, when: f64) -> Option<Typed> {
        let typed = self.coming.as_ref()?;
        let ours = self.ours.iter().find(|ours| ours.id() == typed.id)?;
        if !ours.is(words) && when < typed.when - APART {
            return None;
        }
        self.flow.stood(&typed.id);
        self.coming.take()
    }

    /// The transcript has the message of `item` as record `uuid`. One told as
    /// it was typed gets what it did not have then: its pictures, and words a
    /// hook made of it. A client's is as the client has it.
    pub(super) fn written(&mut self, item: &J, words: &str, content: Option<&J>, uuid: &str) {
        let Some(id) = item.str("id").filter(|id| id.starts_with(TYPED)) else { return };
        let mut user = self.typed(id.to_owned(), words, content, &[], uuid);
        // The transcript has a picture without its name.
        let files = user.arr("files").iter().enumerate().map(|(at, file)| match item.arr("files").get(at).and_then(|told| told.str("name")) {
            Some(name) if file.get("w").is_some() => file.clone().with("name", name),
            _ => file.clone(),
        });
        user.set("files", J::Arr(files.collect()));
        if user.text() != item.text() {
            self.names.insert(uuid.to_owned(), user.clone());
            self.set(user);
        }
    }

    /// Something of the person's kept `words` back, which began no turn.
    pub fn untyped(&mut self, words: &str) {
        if self.comes(&unpaste(words)) {
            self.never(Some(KEPT_BACK));
        }
    }

    /// The transcript will never have the message typed last. One typed in
    /// the Terminal goes with its turn; one of a client's was not sent, and
    /// says `why`, or it is not known.
    pub fn never(&mut self, why: Option<&str>) {
        let Some(typed) = self.coming.take() else { return };
        let gone = self.flow.never(&typed.turn.id, &typed.id);
        self.takes_back(&typed.id, typed.turn.id, gone, why);
    }

    /// Message `id` goes with turn `turn` and what is `gone` of that.
    fn takes_back(&mut self, id: &str, turn: String, mut gone: Vec<String>, why: Option<&str>) {
        if why == Some(STOPPED) {
            self.events.push(Event::Stopped);
        }
        let ours = self.ours.iter().position(|ours| ours.id() == id).map(|at| self.ours.remove(at).item);
        let ours = ours.or_else(|| self.names.values().find(|item| item.str("id") == Some(id)).cloned());
        gone.push(turn);
        let ours = ours.filter(|_| !typed_there(id));
        if ours.is_none() {
            gone.push(id.to_owned());
        }
        self.made.retain(|made, _| made != id && !gone.contains(made));
        self.goes(gone);
        match (ours, why) {
            (Some(item), Some(why)) => self.events.push(Event::Set(item.with("state", "failed").with("why", why))),
            (Some(_), None) => self.events.push(Event::Unsure(id.to_owned())),
            (None, _) => {}
        }
    }

    /// `words` stand in the prompt and Claude Code rests: where they are the
    /// message typed last and nothing came of it, it was stopped before
    /// Claude answered, and goes. Whether that was a client's.
    pub fn taken_back(&mut self, words: &str) -> Option<bool> {
        let words = unpaste(words);
        if let Some(typed) = &self.coming {
            let client = !typed_there(&typed.id);
            return self.comes(&words).then(|| {
                self.never(Some(STOPPED));
                client
            });
        }
        let said = self.said.as_ref().filter(|said| said.words == spaced(&same(&words)))?;
        if self.made.iter().any(|(id, after)| *after == self.now && *id != said.id && *id != said.turn) {
            return None;
        }
        let Said { id, turn, .. } = self.said.take()?;
        let gone = self.flow.never(&turn, &id);
        self.turn.take_if(|running| running.id == turn);
        self.ended.take_if(|(_, ended)| *ended == turn);
        let client = !typed_there(&id);
        self.takes_back(&id, turn, gone, Some(STOPPED));
        Some(client)
    }
}

/// Whether message `id` was typed in the Terminal, and no client's.
fn typed_there(id: &str) -> bool {
    id.starts_with(TYPED) || id.starts_with("u-")
}

#[cfg(test)]
mod tests {
    use super::super::super::claude::iso_ms;
    use super::super::tests::{came_of, claude};
    use super::*;

    fn at(second: f64) -> f64 {
        iso_ms("2026-12-26T19:00:00.000Z").unwrap() + second * 1000.0
    }

    /// The row of a message typed in `second`, after row `parent`.
    fn person(uuid: &str, parent: &str, second: f64, words: &str) -> String {
        format!(r#"{{"parentUuid":{parent},"type":"user","uuid":"{uuid}","timestamp":"2026-12-26T19:00:{second:06.3}Z","promptSource":"typed","message":{{"role":"user","content":{words}}}}}"#)
    }

    fn items(reader: &mut Transcript) -> Vec<J> {
        let item = |event| if let Event::Set(item) = event { Some(item) } else { None };
        reader.take().into_iter().filter_map(item).collect()
    }

    const TEXT: &str = r#"{"type":"text","text":"I look at it."}"#;

    /// Its turn runs from then on: what Claude does is under it before the
    /// transcript has either, and both stay the items they are.
    #[test]
    fn a_typed_message_begins_its_turn_at_once_and_both_stay_as_the_transcript_has_them() {
        let mut reader = Transcript::new("/tmp/orbit");
        reader.typed_now("Go on", &[], at(0.0));
        let (user, turn) = (format!("typed-{}", at(0.0)), format!("t-typed-{}", at(0.0)));
        let first = items(&mut reader);
        assert_eq!(first.iter().map(|item| item.str("id").unwrap()).collect::<Vec<_>>(), [&user, &turn]);
        assert_eq!((first[0].str("text"), first[0].str("state"), first[1].num("began"), first[1].get("end")), (Some("Go on"), Some("sent"), Some(at(0.0)), None));
        assert!(reader.ahead() && !reader.running() && reader.turn().as_ref() == Some(&turn));
        reader.answers("t.0", at(1.0));
        reader.flows("t.0", J::parse(r#"[[0,"I look"]]"#).unwrap().as_arr(), at(2.0));
        assert_eq!(items(&mut reader)[0].str("turn"), Some(turn.as_str()));
        // Told to a reader that came later, it is the same one.
        reader.typed_now("Go on", &[], at(0.0));
        assert!(reader.take().is_empty());
        reader.line(person("u1", "null", 0.01, r#""Go on""#).as_bytes());
        let has = items(&mut reader);
        assert_eq!((has.len(), has[0].str("id"), has[0].num("began"), has[0].str(RECORD), has[0].get("end")), (1, Some(turn.as_str()), Some(at(0.01)), Some("u1"), None));
        assert!(!reader.ahead() && reader.running());
        reader.line(claude("a1", TEXT, "\"end_turn\"").as_bytes());
        assert_eq!(came_of(&mut reader), ["text w-t.0.0 I look at it.", "turn done"]);
        // And where the transcript has it already, it tells of it.
        reader.typed_now("Go on", &[], at(0.0));
        assert!(reader.take().is_empty() && !reader.ahead());
        let mut again = reader.anew("/tmp/orbit");
        again.line(person("u1", "null", 0.01, r#""Go on""#).as_bytes());
        assert_eq!(items(&mut again).iter().map(|item| item.str("id").unwrap().to_owned()).collect::<Vec<_>>(), [user, turn]);
    }

    /// A client's own message is told sent, and begins its turn, as its Return
    /// is through.
    #[test]
    fn a_message_of_a_clients_begins_its_turn_as_it_is_typed_too() {
        let mut reader = Transcript::new("/tmp/orbit");
        reader.expect("Look at this\n/tmp/up/a.png", vec!["/tmp/up/a.png".into()], J::obj().with("id", "i1").with("kind", "user").with("text", "Look at this"));
        reader.typed_now("[Image #1] Look at this", &[J::obj().with("name", "a.png")], at(0.0));
        assert_eq!(came_of(&mut reader), ["Sent(\"i1\")", "begins i1", "turn begins"]);
        reader.line(person("u1", "null", 0.0, r#""[Image #1] Look at this""#).as_bytes());
        assert_eq!(came_of(&mut reader), ["turn begins"]);
        // One that a hook kept back was not sent, and its turn is none.
        reader.expect("Not this", Vec::new(), J::obj().with("id", "i2").with("kind", "user").with("text", "Not this"));
        reader.line(claude("a1", TEXT, "\"end_turn\"").as_bytes());
        reader.typed_now("Not this", &[], at(6.0));
        reader.take();
        reader.untyped("Another");
        reader.untyped("Not this");
        let mut told = reader.take();
        assert!(matches!(&told[0], Event::Gone(gone) if *gone == [format!("t-typed-{}", at(6.0))]), "{told:?}");
        let Event::Set(item) = told.remove(1) else { panic!("its message") };
        assert_eq!((item.str("id"), item.str("state"), item.str("why"), item.str("text")), (Some("i2"), Some("failed"), Some(KEPT_BACK), Some("Not this")));
        // Nobody knows of one that Claude Code said nothing more of.
        reader.expect("Or this", Vec::new(), J::obj().with("id", "i3").with("kind", "user").with("text", "Or this"));
        reader.typed_now("Or this", &[], at(7.0));
        reader.take();
        reader.never(None);
        assert_eq!(came_of(&mut reader), [format!("gone t-typed-{}", at(7.0)), "Unsure(\"i3\")".into()]);
    }

    /// What the transcript has yet to say of the turn before is read later: it
    /// stands before the message, and ends that turn, not the new one.
    #[test]
    fn what_is_left_of_the_turn_before_is_told_before_the_message_and_ends_that_one() {
        let mut reader = Transcript::new("/tmp/orbit");
        reader.line(person("u1", "null", 0.0, r#""Go""#).as_bytes());
        reader.take();
        reader.typed_now("Go on", &[], at(8.0));
        let message = format!("typed-{}", at(8.0));
        let first = items(&mut reader);
        // Over as far as anybody knows, since nothing runs there.
        assert_eq!((first[1].str("id"), first[1].str("end"), first[1].num("ms")), (Some("t-u1"), Some("done"), Some(8000.0)));
        reader.line(claude("a1", TEXT, "null").as_bytes());
        reader.line(br#"{"type":"system","subtype":"turn_duration","uuid":"s1","timestamp":"2026-12-26T19:00:06.000Z","durationMs":6000}"#);
        let late = items(&mut reader);
        assert_eq!((late[0].str("text"), late[0].str("turn"), late[0].str(AHEAD_OF)), (Some("I look at it."), Some("t-u1"), Some(message.as_str())));
        assert_eq!((late[1].str("id"), late[1].str("end"), late[1].num("ms")), (Some("t-u1"), Some("done"), Some(6000.0)));
        assert!(reader.ahead());
        reader.line(person("u2", "\"s1\"", 8.0, r#""Go on""#).as_bytes());
        assert_eq!(items(&mut reader).iter().map(|item| item.str("id").unwrap().to_owned()).collect::<Vec<_>>(), [format!("t-{message}")]);
    }

    /// One the transcript has in other words, as a hook changed them, or with
    /// the pictures pasted into it, is the same message; another is not.
    #[test]
    fn the_same_message_has_the_words_and_the_pictures_of_the_transcript() {
        let mut reader = Transcript::new("/tmp/orbit");
        reader.typed_now("Go on", &[], at(0.0));
        reader.take();
        reader.line(person("u1", "null", 0.0, r#""Go on, in Turkish""#).as_bytes());
        assert_eq!(came_of(&mut reader), [format!("user typed-{} Go on, in Turkish", at(0.0)), "turn begins".into()]);
        reader.typed_now("[Image #1] Look", &[J::obj().with("name", "blue.png").with("type", "image/png")], at(1.0));
        let first = items(&mut reader).into_iter().find(|item| item.str("kind") == Some("user")).unwrap();
        assert_eq!((first.str("text"), first.arr("files")[0].str("name")), (Some("Look"), Some("blue.png")));
        const PIXEL: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
        let content = format!(r#"[{{"type":"text","text":"[Image #1] Look"}},{{"type":"image","source":{{"type":"base64","media_type":"image/png","data":"{PIXEL}"}}}}]"#);
        reader.line(person("u2", "\"u1\"", 1.0, &content).as_bytes());
        let has = items(&mut reader).into_iter().find(|item| item.str("kind") == Some("user")).unwrap();
        assert_eq!((has.str("id"), has.str("text"), has.arr("files").len()), (Some(format!("typed-{}", at(1.0)).as_str()), Some("Look"), 1));
        assert_eq!((has.arr("files")[0].str("name"), has.arr("files")[0].num("w")), (Some("blue.png"), Some(1.0)));
        // Of a message typed before it nothing is taken for it.
        reader.typed_now("The third", &[], at(9.0));
        reader.take();
        reader.line(person("u3", "\"u2\"", 4.0, r#""Between""#).as_bytes());
        let told = came_of(&mut reader);
        assert!(told[0] == format!("gone t-typed-{0} typed-{0}", at(9.0)) && told[2..] == ["user u-u3 Between", "turn begins"], "{told:#?}");
    }

    /// Stopped before Claude answered, a message stands in the prompt again:
    /// it was never said, whether the transcript has it or not.
    #[test]
    fn a_message_that_was_taken_back_into_the_prompt_goes_with_its_turn() {
        let mut reader = Transcript::new("/tmp/orbit");
        reader.typed_now("Go on", &[], at(0.0));
        reader.answers("t.0", at(0.5));
        reader.flows("t.0", J::parse(r#"[[0,"Hm.","thought"]]"#).unwrap().as_arr(), at(1.0));
        reader.take();
        assert_eq!(reader.taken_back("Something else"), None);
        assert_eq!(reader.taken_back("Go on"), Some(false));
        assert_eq!(came_of(&mut reader), ["Stopped".to_owned(), format!("gone w-t.0.0 t-typed-{0} typed-{0}", at(0.0))]);
        assert!(reader.turn().is_none());
        // What comes of that request after all is nobody's.
        reader.flows("t.0", J::parse(r#"[[0," So","thought"]]"#).unwrap().as_arr(), at(1.5));
        assert!(reader.take().is_empty());
        // The transcript has it, and nothing came of it.
        reader.typed_now("Go on", &[], at(2.0));
        reader.line(person("u1", "null", 2.0, r#""Go on""#).as_bytes());
        reader.take();
        assert_eq!(reader.taken_back("Go on"), Some(false));
        assert_eq!(came_of(&mut reader), ["Stopped".to_owned(), format!("gone t-typed-{0} typed-{0}", at(2.0))]);
        // A client's says so, and is not taken away with the next message.
        reader.expect("Go on", Vec::new(), J::obj().with("id", "i1").with("kind", "user").with("text", "Go on"));
        reader.line(person("u2", "null", 3.0, r#""Go on""#).as_bytes());
        reader.take();
        assert_eq!(reader.taken_back("Go on"), Some(true));
        assert_eq!(items(&mut reader)[0].str("why"), Some(STOPPED));
        reader.line(person("u3", "null", 4.0, r#""Go on, please""#).as_bytes());
        assert_eq!(came_of(&mut reader), ["user u-u3 Go on, please", "turn begins"]);
        // Claude answered: the same words are typed once more.
        reader.line(claude("a1", TEXT, "null").as_bytes());
        assert_eq!(reader.taken_back("Go on, please"), None);
    }

    /// What was said into it meanwhile came of it as little, once that is out
    /// of the queue again: a client's, and one typed there.
    #[test]
    fn a_message_goes_back_into_the_prompt_after_those_that_waited_behind_it() {
        let queue = |operation: &str, words: &str, second: u32| format!(r#"{{"type":"queue-operation","operation":"{operation}","timestamp":"2026-12-26T19:00:{second:02}.000Z","content":"{words}"}}"#);
        for recalls in [true, false] {
            let mut reader = Transcript::new("/tmp/orbit");
            let sent = |id: &str, words: &str| J::obj().with("id", id).with("kind", "user").with("text", words);
            reader.expect("Go on", Vec::new(), sent("i1", "Go on"));
            reader.line(person("u1", "null", 2.0, r#""Go on""#).as_bytes());
            if recalls {
                reader.expect("And the docs", Vec::new(), sent("i2", "And the docs"));
            }
            reader.line(queue("enqueue", "And the docs", 3).as_bytes());
            reader.take();
            assert_eq!(reader.taken_back("Go on"), None, "it waits behind it");
            reader.recalls = recalls;
            reader.line(queue("popAll", "And the docs", 4).as_bytes());
            assert_eq!(reader.take().contains(&Event::Unread("i2".into())), recalls);
            assert_eq!(reader.taken_back("Go on"), Some(true), "{recalls}");
            assert_eq!(items(&mut reader)[0].str("why"), Some(STOPPED));
        }
    }

    /// A goal is Claude Code's own command and begins a turn; another that
    /// was typed to begin one did, though Claude was never asked.
    #[test]
    fn a_command_that_begins_a_turn_is_its_message() {
        let row = |n: usize, name: &str, with: &str| {
            let words = format!("<command-name>/{name}</command-name>\\n            <command-message>{name}</command-message>\\n            <command-args>{with}</command-args>");
            let before = if n == 1 { "null".to_owned() } else { format!("\"u{}\"", n - 1) };
            format!(r#"{{"parentUuid":{before},"type":"user","uuid":"u{n}","timestamp":"2026-12-26T19:00:{n:02}.000Z","message":{{"role":"user","content":"{words}"}}}}"#)
        };
        let mut reader = Transcript::new("/tmp/orbit");
        reader.line(row(1, "goal", "all tests pass").as_bytes());
        reader.line(row(2, "model", "opus").as_bytes());
        assert_eq!(came_of(&mut reader), ["user u-u1 /goal all tests pass", "turn begins"]);
        for (n, name, with, typed) in [(3, "goal", "it is fast", "/goal it is fast"), (4, "security-review", "", "/security-review")] {
            reader.typed_now(typed, &[], at(n as f64));
            reader.take();
            reader.line(row(n, name, with).as_bytes());
            assert_eq!(came_of(&mut reader), ["turn done", "turn begins"], "{typed}");
            assert!(!reader.ahead() && reader.running());
        }
    }

    /// Whoever comes later hears what was written last there, also where that
    /// was in another conversation, before this one began.
    #[test]
    fn what_was_written_before_a_message_is_not_of_its_turn() {
        let mut reader = Transcript::new("/tmp/orbit");
        reader.answers("t.0", at(0.0));
        reader.flows("t.0", J::parse(r#"[[0,"Of before."],[]]"#).unwrap().as_arr(), at(4.0));
        reader.typed_now("Go on", &[], at(5.0));
        reader.line(person("u1", "null", 5.0, r#""Go on""#).as_bytes());
        reader.answers("t.1", at(5.5));
        reader.flows("t.1", J::parse(r#"[[0,"I look at it."],[]]"#).unwrap().as_arr(), at(6.0));
        assert_eq!(came_of(&mut reader)[2..], ["turn begins", "~text w-t.1.0 I look at it."]);
        // One the mod told nothing of, as of before 0.51.
        let mut reader = Transcript::new("/tmp/orbit");
        reader.answers("t.0", at(0.0));
        reader.flows("t.0", J::parse(r#"[[0,"Of before."],[]]"#).unwrap().as_arr(), at(4.0));
        reader.line(person("u1", "null", 5.0, r#""Go on""#).as_bytes());
        assert_eq!(came_of(&mut reader), ["user u-u1 Go on", "turn begins"]);
    }

    /// The model and how hard it thinks are known as it is asked.
    #[test]
    fn the_model_that_is_asked_is_known_before_it_answers() {
        let mut reader = Transcript::new("/tmp/orbit");
        reader.asked_of(Some("claude-opus-5-6".into()), Some("max".into()));
        assert_eq!((reader.model.as_deref(), reader.effort.as_deref()), (Some("claude-opus-5-6"), Some("max")));
        // Of a larger size, and one that takes no effort.
        reader.asked_of(Some("claude-opus-5-6[1m]".into()), None);
        assert_eq!((reader.model.as_deref(), reader.effort.as_deref()), (Some("claude-opus-5-6"), Some("max")));
        reader.asked_of(Some("claude-sonnet-5-6".into()), None);
        assert_eq!((reader.model.as_deref(), reader.requested.as_deref()), (Some("claude-sonnet-5-6"), Some("claude-sonnet-5-6")));
    }
}

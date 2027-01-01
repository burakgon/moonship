//! What a person sent from a chat's field and the chat's program has not
//! answered yet. It is kept beside the draft until it was taken: where the
//! connection was gone and nobody knew it yet, it stood nowhere else once the
//! window closed. The window that opens next asks of each, by the key it went
//! with, whether it was taken. What was not stands in the field again, as not
//! sent: it goes when a person sends it, and never twice by itself.

use super::chips::{self, Quote};
use super::composer::Composer;
use super::listed;
use super::view::Talk;
use crate::chat::js::J;

/// The name of the list they are kept in.
pub(super) const LIST: &str = "sent";

/// Each is one by its key.
pub(super) fn same(one: &J, other: &J) -> bool {
    one.str("key") == other.str("key")
}

/// Why one did not go that the chat's program never had.
pub(super) const LOST: &str = "the connection to the chat was lost before it got there.";

/// That what was written did not go, for `why`.
pub(super) fn not_sent(why: &str) -> String {
    format!("What you wrote was not sent: {why}")
}

/// A message, a command with words after it, a line to run, or an approval's
/// no with words.
#[derive(Debug, Clone)]
pub struct Sent {
    /// The key it went with, by which the chat's program knows it.
    pub key: String,
    /// What was asked of the program, as its request says it.
    what: String,
    /// The approval it is the no of.
    ask: Option<String>,
    /// What stood in the field.
    pub draft: J,
    /// The last the chat had told as it went.
    after: Option<String>,
    /// An earlier window sent it, and heard no answer.
    pub earlier: bool,
}

impl Sent {
    fn j(&self) -> J {
        let mut kept = J::obj().with("key", self.key.as_str()).with("do", self.what.as_str()).with("draft", self.draft.clone());
        for (name, value) in [("ask", &self.ask), ("after", &self.after)] {
            if let Some(value) = value {
                kept.set(name, value.as_str());
            }
        }
        kept
    }

    /// One an earlier window kept.
    fn of(kept: &J) -> Option<Sent> {
        let word = |name: &str| kept.str(name).map(str::to_owned);
        let key = word("key").filter(|key| crate::chat::valid_key(key))?;
        Some(Sent { key, what: word("do")?, ask: word("ask"), draft: kept.get("draft")?.clone(), after: word("after"), earlier: true })
    }

    /// The words as the chat's program has them.
    fn words(&self) -> String {
        let quotes: Vec<Quote> = self.draft.arr("quotes").iter().filter_map(Quote::of).collect();
        chips::message(&quotes, self.draft.str("text").unwrap_or_default())
    }
}

impl Composer {
    /// Takes up what an earlier window sent and heard no answer to. Where it
    /// cannot be read it stays, and is looked for again.
    pub(super) fn read_sent(&mut self) {
        let Some(path) = self.sent_path() else { return };
        match listed::read(&path, LIST) {
            Ok(rows) => {
                let known = |sent: &Sent| self.in_flight.iter().any(|one| one.key == sent.key);
                let sent: Vec<Sent> = rows.iter().filter_map(Sent::of).filter(|sent| !known(sent)).collect();
                self.sent_kept.extend(sent.iter().map(Sent::j));
                self.in_flight.splice(0..0, sent);
            }
            Err(why) => self.stays_unread(&why),
        }
    }

    /// Keeps `sent` until it is answered.
    fn went(&mut self, sent: Sent) {
        self.in_flight.push(sent);
        let _ = self.keep_sent();
    }

    /// What went with `key`, now that it is answered: it is kept no longer.
    pub(super) fn answered(&mut self, key: &str) -> Option<Sent> {
        let at = self.in_flight.iter().position(|sent| sent.key == key)?;
        let sent = self.in_flight.remove(at);
        let _ = self.keep_sent();
        Some(sent)
    }

    /// Takes along what another field sent and heard no answer to.
    pub(super) fn takes_sent(&mut self, from: &mut Composer) {
        if from.in_flight.is_empty() {
            return;
        }
        self.in_flight.append(&mut from.in_flight);
        // It is kept there until it is here.
        if self.keep_sent().is_ok() {
            let _ = from.keep_sent();
        }
    }

    /// Keeps what is on its way beside the draft, with what other windows of
    /// this chat have there. It is in memory as well: what this disk does not
    /// take is lost only should the window close before its answer.
    pub(super) fn keep_sent(&mut self) -> Result<(), String> {
        let Some(path) = self.sent_path() else { return Ok(()) };
        listed::keep(&path, LIST, &mut self.sent_kept, self.in_flight.iter().map(Sent::j).collect(), same)
    }
}

/// What of `given` the field does not hold yet: the chat's program may still
/// tell the draft it was before it went.
fn missing(given: &J, held: &J) -> J {
    let mut rest = J::obj();
    let text = given.str("text").unwrap_or_default();
    if !super::answers::holds(held.str("text").unwrap_or_default(), text) {
        rest.set("text", text);
    }
    for part in ["quotes", "files", "secrets"] {
        let more: Vec<J> = given.arr(part).iter().filter(|one| !held.arr(part).iter().any(|there| there.text() == one.text())).cloned().collect();
        if !more.is_empty() {
            rest.set(part, J::Arr(more));
        }
    }
    if given.flag("anew") {
        rest.set("anew", true);
    }
    rest
}

impl Talk {
    /// Keeps `draft`, which went with `key`, until it is answered: it is in
    /// the field again should it be refused, or not have got there.
    pub(super) fn keep_sent(&mut self, key: String, draft: J) {
        let waits = self.waits_to_plan(&key);
        let (request, typed) = match waits {
            Some((request, typed)) => (request, typed),
            None => match self.asked.iter().rfind(|(k, _)| *k == key) {
                Some((_, request)) => (request.clone(), None),
                None => return,
            },
        };
        let draft = typed.unwrap_or(draft);
        let ask = request.str("ask").map(str::to_owned);
        let what = request.str("do").unwrap_or_default().to_owned();
        let after = self.conv.items.last().map(|item| item.id.clone());
        self.composer.went(Sent { key, what, ask, draft, after, earlier: false });
    }

    /// Asks the chat's program of each an earlier window sent whether it has
    /// it: by its key and with no words, which sends nothing. One that was
    /// still under way sends nothing either from then on: its key was
    /// answered.
    pub(super) fn settle_sent(&mut self) {
        if !self.conv.ready || !self.composer.in_flight.iter().any(|sent| sent.earlier) {
            return;
        }
        let earlier: Vec<Sent> = self.composer.in_flight.iter().filter(|sent| sent.earlier && !self.asked.iter().any(|(key, _)| *key == sent.key)).cloned().collect();
        for sent in earlier {
            if self.has(&sent) {
                self.composer.answered(&sent.key);
            } else {
                self.ask_by(sent.key, J::obj().with("do", "send").with("text", ""));
            }
        }
    }

    /// Whether the conversation, as told, has `sent`. A program that follows
    /// a Terminal reads its messages back without their keys: there one that
    /// says the same since then is it.
    fn has(&self, sent: &Sent) -> bool {
        if let Some(ask) = &sent.ask {
            return self.conv.get(ask).and_then(|item| item.j.get("answer")).is_some_and(|answer| answer.str("key") == Some(&sent.key));
        }
        let items = &self.conv.items;
        let since = sent.after.as_ref().filter(|_| self.followed).and_then(|last| items.iter().position(|item| item.id == *last));
        let words = sent.words();
        // Words to plan are told without the command they were typed after.
        let planned = words.trim().split_once(char::is_whitespace).filter(|(name, _)| *name == "/plan").map(|(_, words)| words.trim());
        let same = |text: &str| text.trim() == words.trim() || planned == Some(text.trim());
        items.iter().enumerate().any(|(at, item)| item.kind == "user" && (item.j.str("key") == Some(&sent.key) || since.is_some_and(|last| at > last) && same(item.str("text"))))
    }

    /// What the chat's program says of one an earlier window sent: `error`
    /// where it did not take it. Whether to draw.
    pub(super) fn heard_of(&mut self, sent: Sent, error: Option<String>) -> bool {
        let Some(error) = error else { return false };
        let why = if error == crate::chat::NO_WORDS { LOST } else { &error };
        let text = sent.draft.str("text").unwrap_or_default();
        let not_sent = not_sent(why);
        match (&sent.ask, sent.what.as_str()) {
            (Some(ask), _) => self.refused(&J::obj().with("ask", ask.as_str()), Some(text), not_sent),
            (None, "shell") => {
                let did_not_run = format!("“{}” did not run: {why}", text.trim());
                super::panels::shell_refused(self, Some(sent.draft), Some(String::new()));
                self.composer.warning = Some(did_not_run);
            }
            _ => {
                let rest = missing(&sent.draft, &self.composer.draft());
                self.did_not_go(not_sent.clone(), &not_sent, Some(&rest));
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent(key: &str, what: &str, text: &str) -> Sent {
        Sent { key: key.into(), what: what.into(), ask: None, draft: J::obj().with("text", text), after: None, earlier: false }
    }

    /// A folder for the drafts of one test, gone with it.
    struct Folder(std::path::PathBuf);

    impl Folder {
        fn new(of: &str) -> Folder {
            let folder = std::env::temp_dir().join(format!("ms-sent-{of}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            Folder(folder)
        }

        fn composer(&self) -> Composer {
            Composer::kept_in(&self.0, "c0ffee")
        }

        fn keeps(&self) -> bool {
            self.0.join("c0ffee.sent.json").exists()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn what_was_sent_is_kept_beside_the_draft_until_it_is_answered() {
        let folder = Folder::new("kept");
        let mut c = folder.composer();
        c.went(sent("k1", "send", "Measure it again"));
        c.went(Sent { ask: Some("a".into()), after: Some("i5".into()), ..sent("k2", "answer", "with less noise") });
        let again = folder.composer();
        assert!(again.empty());
        let kept: Vec<_> = again.in_flight.iter().map(|s| (s.key.as_str(), s.what.as_str(), s.ask.as_deref(), s.after.as_deref(), s.words(), s.earlier)).collect();
        assert_eq!(kept, [("k1", "send", None, None, "Measure it again".to_owned(), true), ("k2", "answer", Some("a"), Some("i5"), "with less noise".to_owned(), true)]);
        assert!(c.answered("k1").is_some_and(|sent| !sent.earlier) && c.answered("k1").is_none());
        assert_eq!(folder.composer().in_flight.len(), 1);
        assert!(c.answered("k2").is_some() && !folder.keeps());
    }

    /// Two windows with the same chat keep there what each of them sent, and
    /// however many that are.
    #[test]
    fn the_receipt_of_one_window_leaves_what_another_sent() {
        let folder = Folder::new("windows");
        let (mut first, mut second) = (folder.composer(), folder.composer());
        first.went(sent("first", "send", "first"));
        second.went(sent("second", "send", "second"));
        assert!(first.answered("first").is_some());
        drop((first, second));
        let mut next = folder.composer();
        let keys = |c: &Composer| c.in_flight.iter().map(|sent| sent.key.clone()).collect::<Vec<_>>();
        assert_eq!(keys(&next), ["second"]);
        (0..40).for_each(|n| next.went(sent(&format!("k{n}"), "send", "more")));
        drop(next);
        assert_eq!(keys(&folder.composer()).len(), 41);
    }

    /// The field goes to another conversation with what it sent, and leaves
    /// what another window sent from there.
    #[test]
    fn a_field_takes_along_what_it_sent_and_nothing_of_another_window() {
        let folder = Folder::new("goes-on");
        let (mut own, mut other) = (folder.composer(), folder.composer());
        own.set("Half a thought");
        own.keep();
        own.went(sent("own", "send", "first"));
        other.went(sent("other", "send", "second"));
        assert!(own.goes_in(&folder.0, "decade"));
        let keys = |chat: &str| Composer::kept_in(&folder.0, chat).in_flight.iter().map(|sent| sent.key.clone()).collect::<Vec<_>>();
        assert_eq!((keys("decade"), keys("c0ffee")), (vec!["own".to_owned()], vec!["other".to_owned()]));
        assert_eq!((Composer::kept_in(&folder.0, "decade").text(), folder.composer().text()), ("Half a thought", ""));
    }

    /// What cannot be read is left where it is, said, and there once it can be.
    #[cfg(target_os = "linux")]
    #[test]
    fn what_was_sent_and_cannot_be_read_now_is_asked_for_again() {
        use super::super::asking::tests::heard::chat;
        use std::os::unix::fs::PermissionsExt;
        let folder = Folder::new("unread");
        folder.composer().went(sent("k1", "send", "Measure it again"));
        let path = folder.0.join("c0ffee.sent.json");
        let may = |mode| std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        may(0o200);
        let mut talk = chat();
        talk.composer = folder.composer();
        assert!(talk.composer.in_flight.is_empty());
        assert_eq!(talk.composer.warning.as_deref(), Some("Something you wrote here before was not sent, and cannot be read now: Permission denied. Moonship looks for it again."));
        assert!(talk.read_again().is_some() && talk.composer.in_flight.is_empty());
        talk.composer.went(sent("k2", "send", "And the docs"));
        may(0o600);
        talk.composer.unread = Some(std::time::Instant::now());
        assert!(talk.read_again().is_none());
        talk.composer.answered("k2").unwrap();
        assert_eq!((talk.composer.in_flight.len(), folder.composer().in_flight.len()), (1, 1));
    }

    #[test]
    fn only_what_the_field_does_not_hold_comes_back_into_it() {
        let of = |text: &str| J::parse(text).unwrap();
        let given = of(r#"{"text":"Look at this","quotes":[{"from":"Terminal 2","text":"boom"}],"files":[{"path":"/there/a.txt","name":"a.txt","type":"text/plain","bytes":3},{"local":"/here/b.txt","name":"b.txt"}]}"#);
        assert_eq!(missing(&given, &J::obj()).text(), given.text());
        let told = of(r#"{"text":"Look at this","quotes":[{"from":"Terminal 2","text":"boom"}],"files":[{"path":"/there/a.txt","name":"a.txt","type":"text/plain","bytes":3}]}"#);
        assert_eq!(missing(&given, &told).text(), r#"{"files":[{"local":"/here/b.txt","name":"b.txt"}]}"#);
        assert_eq!(missing(&of(r#"{"text":"Look"}"#), &told).text(), r#"{"text":"Look"}"#);
    }

    /// As a window hears its chat: see `asking::tests::heard`.
    #[cfg(target_os = "linux")]
    mod heard {
        use super::super::super::asking::tests::heard::{approval, chat, hears, refused, tells};
        use super::*;
        use crate::app::talk::composer::Editing;
        use crate::chat::NO_WORDS;

        const NOT_SENT: &str = "What you wrote was not sent: the connection to the chat was lost before it got there.";

        /// A chat that opens after a window that sent `sent` and heard no
        /// answer, and has told `items`.
        fn after(folder: &Folder, sent: Sent, items: &str) -> Talk {
            folder.composer().went(sent);
            let mut talk = chat();
            talk.composer = folder.composer();
            hears(&mut talk, &[format!(r#"{{"set":[{items}]}}"#)]);
            talk
        }

        /// The key and the request last asked of the program.
        fn asked(talk: &Talk) -> (&str, &J) {
            talk.asked.last().map(|(key, request)| (key.as_str(), request)).expect("something asked")
        }

        #[test]
        fn what_did_not_get_there_is_in_the_field_as_not_sent_and_goes_by_no_other_hand() {
            let folder = Folder::new("lost");
            let talk = &mut after(&folder, sent("k1", "send", "Measure it again"), r#"{"id":"i1","kind":"user","at":1,"text":"Measure it","key":"k0","state":"sent"}"#);
            talk.settle_sent();
            talk.settle_sent();
            // Asked once, by its key and with no words.
            let (key, request) = asked(talk);
            assert_eq!((key, request.str("do"), request.str("text"), talk.asked.len()), ("k1", Some("send"), Some(""), 1));
            assert!(talk.composer.empty() && folder.keeps());
            hears(talk, &[refused("k1", NO_WORDS)]);
            assert_eq!((talk.composer.text(), talk.composer.warning.as_deref()), ("Measure it again", Some(NOT_SENT)));
            talk.settle_sent();
            assert!(talk.asked.is_empty() && !folder.keeps());
            // Sent again, it is a message like any other.
            assert!(talk.send(false));
            assert_eq!((asked(talk).1.str("text"), folder.keeps()), (Some("Measure it again"), true));
        }

        #[test]
        fn what_was_taken_as_its_window_closed_is_not_written_again() {
            for told in [true, false] {
                let folder = Folder::new("taken");
                let item = if told { r#"{"id":"i1","kind":"user","at":1,"text":"Measure it again","key":"k1","state":"sent"}"# } else { "" };
                let talk = &mut after(&folder, sent("k1", "send", "Measure it again"), item);
                talk.settle_sent();
                assert_eq!(talk.asked.len(), usize::from(!told));
                if !told {
                    hears(talk, &[r#"{"re":"k1","ok":true,"id":"i1"}"#.into()]);
                }
                assert!(talk.composer.empty() && talk.composer.warning.is_none() && !folder.keeps(), "{told}");
            }
        }

        /// The program that follows a Terminal is another by then, and reads
        /// the message back without its key.
        #[test]
        fn what_a_terminal_was_given_is_known_by_its_words_since_then() {
            let said = |id: &str, at: u32| format!(r#"{{"id":"{id}","kind":"user","at":{at},"text":"continue","state":"sent","by":"Terminal"}}"#);
            for (items, taken) in [(said("i1", 1), false), (format!("{},{}", said("i1", 1), said("i2", 2)), true)] {
                // Words to plan are told without their command.
                for line in ["continue", "/plan continue"] {
                    let folder = Folder::new("followed");
                    let talk = &mut after(&folder, Sent { after: Some("i1".into()), ..sent("k1", "send", line) }, &items);
                    talk.followed = true;
                    talk.settle_sent();
                    assert_eq!((talk.asked.is_empty(), folder.keeps()), (taken, !taken), "{line}");
                }
            }
        }

        /// Return comes before the field has heard back the words it told
        /// others a moment ago: they are gone, and the program tells them
        /// still.
        #[test]
        fn words_that_went_do_not_come_back_as_their_own_draft() {
            let folder = Folder::new("echo");
            let talk = &mut chat();
            talk.composer = folder.composer();
            hears(talk, &[r#"{"state":{"can":["draft"]}}"#.into()]);
            let mut time = 0;
            // What the program tells on of a draft, and then answers.
            let mut told = |talk: &mut Talk, text: &str, key: &str| {
                time += 1;
                hears(talk, &[format!(r#"{{"draft":{{"text":"{text}","at":{time}}}}}"#)]);
                talk.heard_draft();
                if !key.is_empty() {
                    hears(talk, &[format!(r#"{{"re":"{key}","ok":true}}"#)]);
                    talk.heard_draft();
                }
            };
            talk.composer.set("Use 2 threads");
            talk.composer.keep();
            talk.say_draft(true);
            assert!(talk.send(false));
            let keys: Vec<(String, String)> = talk.asked.iter().map(|(key, request)| (request.str("do").unwrap().to_owned(), key.clone())).collect();
            let [(_, first), (_, message), (_, emptied)] = &keys[..] else { panic!("{keys:?}") };
            assert_eq!(keys.iter().map(|(what, _)| what.as_str()).collect::<Vec<_>>(), ["draft", "send", "draft"]);
            told(talk, "Use 2 threads", first);
            assert_eq!(talk.composer.text(), "");
            hears(talk, &[format!(r#"{{"re":"{message}","ok":true,"id":"i2"}}"#)]);
            // What is typed on meanwhile stands alone.
            talk.composer.set("2");
            told(talk, "", emptied);
            assert_eq!(talk.composer.text(), "2");
            // Told and answered, it gives way to what another device writes.
            talk.composer.keep();
            talk.say_draft(true);
            let key = asked(talk).0.to_owned();
            told(talk, "2", &key);
            told(talk, "From the phone", "");
            assert_eq!((talk.composer.text(), talk.asked.len()), ("From the phone", 0));
        }

        #[test]
        fn words_the_field_holds_by_then_do_not_stand_in_it_twice() {
            let folder = Folder::new("twice");
            let talk = &mut after(&folder, sent("k1", "send", "Measure it again"), "");
            talk.settle_sent();
            hears(talk, &[r#"{"draft":{"text":"Measure it again","at":5}}"#.into()]);
            talk.heard_draft();
            assert_eq!(talk.composer.text(), "Measure it again");
            hears(talk, &[refused("k1", NO_WORDS)]);
            assert_eq!((talk.composer.text(), talk.composer.warning.as_deref()), ("Measure it again", Some(NOT_SENT)));
        }

        #[test]
        fn what_did_not_get_there_stays_out_of_a_waiting_message_that_is_being_changed() {
            let folder = Folder::new("changed");
            let talk = &mut after(&folder, sent("k1", "send", "Measure it again"), "");
            talk.composer.set("Then the docs");
            talk.composer.editing = Some(Editing { id: None, place: 0, before: J::obj(), dropping: None, was: None });
            talk.settle_sent();
            hears(talk, &[refused("k1", NO_WORDS)]);
            assert_eq!(talk.composer.text(), "Then the docs");
            assert!(talk.send(false));
            assert_eq!((asked(talk).1.str("text"), talk.composer.text()), (Some("Then the docs"), "Measure it again"));
        }

        /// The words of an approval's no are its no again where it asks still,
        /// and a message of their own under another.
        #[test]
        fn a_no_that_did_not_get_there_is_the_no_of_the_approval_it_was_for() {
            for (now, its_own) in [("a", true), ("b", false)] {
                let folder = Folder::new("no");
                let talk = &mut after(&folder, Sent { ask: Some("a".into()), ..sent("k1", "answer", "with less noise") }, "");
                hears(talk, &tells(now, &approval("cargo bench"), "open"));
                talk.settle_sent();
                hears(talk, &[refused("k1", NO_WORDS)]);
                assert_eq!((talk.composer.text(), talk.composer.warning.as_deref()), ("with less noise", Some(NOT_SENT)));
                assert_eq!(talk.a_message(), !its_own);
                assert!(talk.asked.is_empty());
                assert_eq!(talk.instead(), its_own);
                if its_own {
                    let request = asked(talk).1;
                    assert_eq!((request.str("ask"), request.str("choice"), request.str("words")), (Some("a"), Some("no"), Some("with less noise")));
                }
            }
        }

        #[test]
        fn a_no_the_chat_has_is_not_written_again() {
            let folder = Folder::new("no-taken");
            let talk = &mut after(&folder, Sent { ask: Some("a".into()), ..sent("k1", "answer", "with less noise") }, "");
            hears(talk, &tells("a", &format!(r#"{},"answer":{{"by":"studio","choice":"no","words":"with less noise","key":"k1"}}"#, approval("cargo bench")), "answered"));
            talk.settle_sent();
            assert!(talk.asked.is_empty() && talk.composer.empty() && !folder.keeps());
        }

        #[test]
        fn a_line_that_did_not_run_is_a_line_to_run_again() {
            let folder = Folder::new("line");
            let talk = &mut after(&folder, sent("k1", "shell", "!cargo bench"), "");
            talk.settle_sent();
            hears(talk, &[refused("k1", NO_WORDS)]);
            assert_eq!((talk.composer.text(), talk.composer.bang), ("!cargo bench", true));
            assert_eq!(talk.composer.warning.as_deref(), Some("“!cargo bench” did not run: the connection to the chat was lost before it got there."));
        }
    }
}

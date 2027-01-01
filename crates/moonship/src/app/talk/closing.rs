//! What is written in a chat as its tab closes and was never sent. The words
//! of its field, those under a question nobody took an answer to, and the
//! notes that wait on a plan go into the project's drafts, as ⌘S puts them
//! there, and out of them again should the tab come back. Until it closed for
//! good the chat has them too, as kept on the disk: a window that is lost
//! meanwhile loses nothing.
use super::answers::kept_under_asks;
use super::chips::{Parked, says_nothing};
use super::composer::Composer;
use super::*;
use crate::chat::js::J;

/// What was written in the chat of one Terminal that closes, and not sent.
pub struct Written {
    terminal: u32,
    /// The chat, or the conversation of an agent in its Terminal, by which
    /// its field is kept.
    name: String,
    /// The computer and the folder of the project whose drafts take it, if
    /// any.
    project: Option<(String, String)>,
    drafts: Vec<J>,
    /// The same as the project's list has them.
    aside: Vec<J>,
    /// The chat has it no more.
    let_go: bool,
}

impl Written {
    pub fn terminal(&self) -> u32 {
        self.terminal
    }

    /// Whether it is in the drafts.
    pub fn is_aside(&self) -> bool {
        !self.aside.is_empty()
    }

    fn put(&mut self) -> Result<(), String> {
        let (computer, root) = self.project.as_ref().ok_or("Only a chat of a saved project has drafts to keep it in.")?;
        let mut parked = Parked::of(computer, root);
        for draft in &self.drafts {
            // One left there by a close that failed is not put there twice.
            let left = |kept: &&J| kept.get("parked").is_some_and(|at| draft.clone().with("parked", at.clone()).with("chat", self.name.as_str()).text() == kept.text());
            if let Some(kept) = parked.drafts.iter().find(left) {
                self.aside.push(kept.clone());
                continue;
            }
            parked.park(draft.clone(), &self.name)?;
            self.aside.extend(parked.drafts.last().cloned());
        }
        Ok(())
    }

    fn take_back(&mut self) {
        if let Some((computer, root)) = &self.project
            && self.is_aside()
        {
            Parked::of(computer, root).let_go(&std::mem::take(&mut self.aside));
        }
    }

    /// Whether this is what a chat holds still. Another screen may have
    /// written in it since: that is put aside then.
    fn is_all(&mut self, now: Vec<J>) -> bool {
        if now.iter().map(J::text).eq(self.drafts.iter().map(J::text)) {
            return self.is_aside();
        }
        self.take_back();
        self.drafts = now;
        self.put().is_ok()
    }
}

/// Puts all of it into the drafts of its projects; or, with why, none.
pub fn put_aside(written: &mut [Written]) -> Result<(), String> {
    let put = written.iter_mut().try_for_each(Written::put);
    if put.is_err() {
        take_back(written);
    }
    put
}

/// Takes it out of the drafts again: the chats that have it came back.
pub fn take_back(written: &mut [Written]) {
    written.iter_mut().for_each(Written::take_back);
}

/// All that a field and the questions over it hold.
fn drafts(composer: &Composer, under_asks: Vec<String>) -> Vec<J> {
    let field = (!composer.empty()).then(|| composer.draft());
    // What stood in the field before a waiting message was taken up to be
    // changed in it.
    let before = composer.editing.as_ref().map(|editing| editing.before.clone());
    let mut drafts: Vec<J> = field.into_iter().chain(before).chain(under_asks.into_iter().map(|words| J::obj().with("text", words))).collect();
    drafts.retain(|draft| !says_nothing(draft));
    drafts
}

impl Talk {
    fn written(&self) -> Vec<J> {
        let mut words = self.written_under_asks();
        words.extend(self.notes_written());
        drafts(&self.composer, words)
    }
}

/// The same of a chat this window has not opened, as an earlier one kept it.
fn written_there(route: &Connection, name: &str, composer: &Composer) -> Vec<J> {
    let mut words = kept_under_asks(composer);
    words.extend(super::plan_notes::written_in(route.name(), name));
    drafts(composer, words)
}

/// All that was written in the chat `chat` whose start came to nothing, in its
/// order, and the files of what was not sent: what waited there (`said`), one
/// of it as it stood in the field to be changed, then what the field held, as
/// this window kept it or, where that is newer, as its computer has it
/// (`told`).
pub fn all_written(chat: &str, said: &[String], told: &str) -> (Vec<String>, Vec<J>) {
    in_order(&Composer::new(Some(chat)), said, J::parse(told).as_ref())
}

fn in_order(composer: &Composer, said: &[String], told: Option<&J>) -> (Vec<String>, Vec<J>) {
    let words = |draft: &J| {
        let quotes: Vec<_> = draft.arr("quotes").iter().filter_map(Quote::of).collect();
        super::chips::message(&quotes, draft.str("text").unwrap_or_default()).trim().to_owned()
    };
    let mut all: Vec<String> = said.iter().map(|one| one.trim().to_owned()).collect();
    // Sent, and the chat ended before it had it.
    let on_its_way = composer.in_flight.iter().map(|sent| &sent.draft).filter(|draft| !all.contains(&words(draft))).collect::<Vec<_>>();
    let field = composer.draft();
    let mut unsent: Vec<J> = on_its_way.into_iter().cloned().collect();
    if let Some(editing) = &composer.editing {
        let (was, now) = (editing.was.as_ref().map(words), words(&field));
        let place = was.and_then(|was| all.iter().position(|one| *one == was));
        match place {
            _ if now.is_empty() => {}
            Some(place) => all[place] = now,
            None => all.insert(editing.place.min(all.len()), now),
        }
        unsent.extend([J::obj().with("files", J::Arr(field.arr("files").to_vec())), editing.before.clone()]);
    } else if let Some(told) = told.filter(|told| composer.takes_theirs(told.num("at").unwrap_or(0.))) {
        // Another screen wrote there since. The files of this computer that
        // stand here never went there.
        let own = field.arr("files").iter().filter(|file| file.get("local").is_some()).cloned();
        let files = own.chain(super::chips::files_told(told)).collect();
        unsent.push(told.clone().with("files", J::Arr(files)));
    } else {
        unsent.push(field);
    }
    all.extend(unsent.iter().map(words));
    all.retain(|one| !one.is_empty());
    (all, unsent.iter().flat_map(|draft| draft.arr("files")).cloned().collect())
}

/// A page has what stood in the field of the chat `chat`, which is no more: it
/// goes from there once that page is on the disk.
pub fn forget_field(chat: &str) {
    crate::app::kept::settle();
    let mut composer = Composer::new(Some(chat));
    composer.clear();
    composer.keep();
    composer.sent_path().map(std::fs::remove_file);
}

impl Talks {
    /// What was written and not sent in the chats of Terminals that close
    /// together, each with the project whose drafts take it, by its folder:
    /// also in those this window has not opened yet, as an earlier one kept
    /// it.
    pub fn written(&self, route: &Connection, bar: &Bar, closing: &[u32], into: impl Fn(u32) -> Option<String>) -> Vec<Written> {
        let talks = self.talks.borrow();
        let of = |&id: &u32| {
            let name = bar.chat_of(id).or_else(|| bar.talk_of(id))?;
            let drafts = match talks.iter().find(|t| t.terminal == id && t.route.same(route)) {
                Some(talk) => talk.written(),
                None => written_there(route, name, &Composer::new(Some(name))),
            };
            let project = into(id).map(|root| super::drafts_of(route, bar, &root));
            (!drafts.is_empty()).then(|| Written { terminal: id, name: name.to_owned(), project, drafts, aside: Vec::new(), let_go: false })
        };
        closing.iter().filter_map(of).collect()
    }

    /// The chats end now: what was written in them is in the drafts alone.
    pub fn forget_written(&mut self, route: &Connection, written: &mut [Written]) {
        for gone in written.iter_mut().filter(|gone| gone.is_aside()) {
            if let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == gone.terminal && t.route.same(route)) {
                if gone.is_all(talk.written()) {
                    gone.let_go = true;
                    talk.composer.clear();
                    talk.composer.keep();
                    talk.forget_asks();
                    talk.forget_notes();
                }
                continue;
            }
            let mut composer = Composer::new(Some(&gone.name));
            if gone.is_all(written_there(route, &gone.name, &composer)) {
                gone.let_go = true;
                composer.clear();
                composer.keep();
                composer.forget_asks();
                super::plan_notes::forget_in(route.name(), &gone.name);
            }
        }
    }

    /// The chats did not end after all: what they let go of is in their
    /// fields again, where nothing was written since; one that did not has
    /// all of it still, where it was written. It stays in the drafts too
    /// unless that is `sure`.
    pub fn give_back(&mut self, route: &Connection, written: &mut [Written], sure: bool) {
        for back in written.iter_mut().filter(|back| back.is_aside()) {
            if !back.let_go {
                if sure {
                    back.take_back();
                }
                continue;
            }
            let give = |composer: &mut Composer| {
                let empty = composer.empty() && composer.editing.is_none();
                if empty {
                    back.drafts.iter().for_each(|draft| composer.add(draft));
                }
                empty && matches!(composer.keep(), composer::Kept::Yes)
            };
            let given = match self.talks.get_mut().iter_mut().find(|t| t.terminal == back.terminal && t.route.same(route)) {
                Some(talk) => {
                    let given = give(&mut talk.composer);
                    talk.restore_files();
                    given
                }
                None => give(&mut Composer::new(Some(&back.name))),
            };
            if given && sure {
                back.take_back();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a close that failed left in the drafts is there once, however
    /// often its chat closes, and goes from there as the chat comes back.
    #[test]
    fn what_a_failed_close_left_in_the_drafts_is_not_put_there_twice() {
        let own = std::env::temp_dir().join(format!("ms-closing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&own);
        crate::app::kept::TESTS.with(|t| *t.borrow_mut() = Some(own.clone()));
        let words = |text: &str| J::obj().with("text", text);
        let closes = |chat: &str, drafts: Vec<J>| Written { terminal: 1, name: chat.into(), project: Some(("studio".into(), "/work/orbit".into())), drafts, aside: Vec::new(), let_go: false };
        let there = || Parked::of("studio", "/work/orbit").drafts.iter().map(|d| d.str("text").unwrap_or_default().to_owned()).collect::<Vec<_>>();
        put_aside(&mut [closes("a", vec![words("one"), words("two")])]).unwrap();
        let mut again = [closes("a", vec![words("one"), words("three")])];
        put_aside(&mut again).unwrap();
        assert_eq!(there(), ["one", "two", "three"]);
        // The same words of another chat are its own.
        put_aside(&mut [closes("b", vec![words("one")])]).unwrap();
        assert_eq!(there(), ["one", "two", "three", "one"]);
        take_back(&mut again);
        assert_eq!(there(), ["two", "one"]);
        let _ = std::fs::remove_dir_all(own);
    }

    /// A page is written by a thread of its own, and the words of the field are
    /// in that page alone once they went from their own file.
    #[test]
    fn what_stood_in_a_field_goes_once_the_page_that_has_it_is_on_the_disk() {
        let folder = std::env::temp_dir().join(format!("ms-field-goes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let (holds, held) = std::sync::mpsc::channel();
        let disk = std::thread::spawn({
            let folder = folder.clone();
            move || {
                let still = crate::app::kept::stands::still(&folder);
                holds.send(()).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(100));
                drop(still);
            }
        });
        held.recv().unwrap();
        crate::app::kept::later(&folder.join("page"), b"half a thought".to_vec(), None);
        forget_field("c0ffee");
        assert_eq!(std::fs::read(folder.join("page")).unwrap_or_default(), b"half a thought");
        disk.join().unwrap();
        let _ = std::fs::remove_dir_all(folder);
    }

    /// A start that came to nothing gives everything back in its order, with
    /// what was not sent yet last: also where one that waits stood in the
    /// field to be changed.
    #[test]
    fn a_start_that_came_to_nothing_gives_back_what_was_sent_and_what_was_not_in_order() {
        let folder = std::env::temp_dir().join(format!("ms-all-written-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let said = ["Run the tests".to_owned(), "Only read, change nothing\n".to_owned()];
        let all = |chat: &str, told: &str| {
            let (written, files) = in_order(&Composer::kept_in(&folder, chat), &said, J::parse(told).as_ref());
            (written.join("|"), files.iter().filter_map(|file| file.str("local").or(file.str("path"))).map(str::to_owned).collect::<Vec<_>>())
        };
        let keep = |chat: &str, whole: &str| std::fs::write(folder.join(format!("{chat}.json")), whole).unwrap();
        assert_eq!(all("a1", ""), ("Run the tests|Only read, change nothing".into(), vec![]));
        // Half a sentence, with a file of this computer and a quote.
        keep("a2", r#"{"text":"half a th","at":9,"quotes":[{"from":"Terminal 2","text":"boom"}],"files":[{"local":"/w/photo.jpg","name":"photo.jpg"}]}"#);
        assert_eq!(all("a2", r#"{"text":"half a","at":5}"#), ("Run the tests|Only read, change nothing|> **Terminal 2**\n>\n> boom\n\nhalf a th".into(), vec!["/w/photo.jpg".into()]));
        // Another screen went on with it: this one's file is still of it.
        assert_eq!(all("a2", r#"{"text":"half a thought","at":12,"files":[{"path":"/up/plan.pdf","name":"plan.pdf"}]}"#), ("Run the tests|Only read, change nothing|half a thought".into(), vec!["/w/photo.jpg".into(), "/up/plan.pdf".into()]));
        // One this window never wrote in.
        assert_eq!(all("a3", r#"{"text":"from the phone","at":12}"#).0, "Run the tests|Only read, change nothing|from the phone");
        // The first is being changed: it is there once, as it reads now.
        keep("a4", r#"{"text":"Run all the tests","at":9,"editing":{"id":"m1","place":0,"was":{"text":"Run the tests"},"before":{"text":"half a th"}}}"#);
        assert_eq!(all("a4", "").0, "Run all the tests|Only read, change nothing|half a th");
        // Taken out of what waits by a chat of before: it goes back there.
        keep("a5", r#"{"text":"And then lint","at":9,"editing":{"place":1,"before":{"text":""}}}"#);
        assert_eq!(all("a5", "").0, "Run the tests|And then lint|Only read, change nothing");
        // Sent as the chat ended, and heard by nobody.
        std::fs::write(folder.join("a6.sent.json"), r#"{"sent":[{"key":"k1","do":"send","draft":{"text":"Run the tests"}},{"key":"k2","do":"send","draft":{"text":"And tell me"}}]}"#).unwrap();
        assert_eq!(all("a6", "").0, "Run the tests|Only read, change nothing|And tell me");
        let _ = std::fs::remove_dir_all(folder);
    }

    /// A tab is back, as its computer went out of reach or did not end it:
    /// what waits on a plan there is on its lines, or in the field where the
    /// chat had let go of it, and never in both.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_tab_that_did_not_close_has_what_was_written_in_it_once() {
        use super::super::plan_notes::tests::{Folder, chat, holds, notes};
        for let_go in [false, true] {
            let _folder = Folder::new(&format!("not-closed-{let_go}"));
            let mut talk = chat();
            notes(&mut talk, 3, "Twice.");
            let (route, project) = (talk.route.clone(), Some(("studio".into(), "/work/orbit".into())));
            let mut written = [Written { terminal: talk.terminal, name: "c1".into(), project, drafts: talk.written(), aside: Vec::new(), let_go: false }];
            let mut talks = Talks::default();
            talks.talks.get_mut().push(talk);
            put_aside(&mut written).unwrap();
            if let_go {
                talks.forget_written(&route, &mut written);
            }
            talks.give_back(&route, &mut written, false);
            let there = if let_go { (vec![("Twice.", "moved")], "Line 3\n> 1. Read it\nTwice.", "") } else { (vec![("Twice.", "waits")], "", "") };
            assert_eq!(holds(&talks.talks.get_mut()[0]), there);
            // It may have ended all the same: the drafts have it too.
            assert_eq!(Parked::of("studio", "/work/orbit").drafts.len(), 1);
        }
    }
}

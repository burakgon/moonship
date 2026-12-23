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
                composer.asks_path().map(std::fs::remove_file);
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

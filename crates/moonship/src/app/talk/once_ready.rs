//! Send pressed while files of the message are still on their way: the
//! message stays in the field, faded, and goes by itself once the last of
//! them is there, whatever is in front by then. A line over the field says
//! so, with Don't Send, which Esc is too. What goes is what stood there as
//! Send was pressed: who changes any of it calls it off, and sends it anew. A
//! file that did not get there holds it up: the line says which and why, with
//! Try Again.

use super::asking::WAITS;
use super::chips::Quote;
use super::composer::{Composer, File, Press};
use super::view::{Talk, Want};
use std::path::PathBuf;

/// What stands in a field, for whether it is still that.
#[derive(Debug, Clone, PartialEq)]
struct Stood {
    words: String,
    quotes: Vec<Quote>,
    /// The person's own files: a JPEG takes the place of one on its way.
    files: Vec<PathBuf>,
    /// The waiting message that is changed there, by its place.
    changes: Option<(Option<String>, usize)>,
}

/// A message that goes once its files are there.
#[derive(Debug, Clone, PartialEq)]
pub struct OnceReady {
    was: Stood,
    /// It waits for the turn that runs, as it was sent.
    after: bool,
    /// That a file holds it up was told where it is not in sight.
    told: bool,
}

impl Stood {
    fn in_field(composer: &Composer) -> Stood {
        Stood {
            words: composer.text().to_owned(),
            quotes: composer.quotes.clone(),
            files: composer.files.iter().map(|file| file.own().to_owned()).chain(composer.restore.iter().map(|kept| kept.str("local").unwrap_or_default().into())).collect(),
            changes: composer.editing.as_ref().map(|editing| (editing.id.clone(), editing.place)),
        }
    }
}

impl Composer {
    /// What stands in the field goes once its files are there; pressed once
    /// more, as the last press says.
    pub(super) fn goes_once_ready(&mut self, after: bool) {
        self.once = Some(OnceReady { was: Stood::in_field(self), after, told: false });
        self.warning = None;
    }

    /// Why a file that did not get there holds up what was sent.
    fn holds_up(&self) -> Option<String> {
        let mut failed = self.files.iter().filter_map(|file| Some((file.shown(), file.failed.as_ref()?)));
        let (name, why) = failed.next()?;
        let more = failed.count();
        let more = if more > 0 { format!(" and {more} more") } else { String::new() };
        Some(format!("{name}{more} did not get there: {}.", why.trim_end_matches('.')))
    }

    /// What the line over the field says while a message waits for its files,
    /// and what its button does.
    pub fn once_says(&self) -> Option<(String, Press)> {
        self.once.as_ref()?;
        if let Some(why) = self.holds_up() {
            return Some((why, Press::TryFiles));
        }
        let coming = self.files.iter().filter(|file| !file.ready()).count();
        // Only while one began to say something to it.
        if coming == 0 {
            let its = if self.files.len() == 1 { "Its file is" } else { "Its files are" };
            return Some((format!("{its} there: it goes by itself unless you say more."), Press::DontSend));
        }
        let what = match (coming, self.files.len()) {
            (1, 1) => "its file is".to_owned(),
            (1, _) => "one more file is".to_owned(),
            (n, all) if n == all => format!("its {n} files are"),
            (n, _) => format!("{n} more files are"),
        };
        Some((format!("Goes by itself once {what} there."), Press::DontSend))
    }
}

impl Talk {
    /// Sends what waited for its files once the last of them is there, and
    /// lets it be where any of it was changed since, or words are heard that
    /// come to it. Whether anything changed. One that a file holds up, out of
    /// sight, is told of once.
    pub fn sends_once_ready(&mut self) -> bool {
        let Some(once) = &self.composer.once else { return false };
        let more = self.composer.editor.heard.as_ref().is_some_and(|heard| !heard.text.is_empty());
        if more || once.was != Stood::in_field(&self.composer) {
            self.composer.once = None;
            return true;
        }
        if let Some(why) = self.composer.holds_up() {
            let told = self.composer.once.as_mut().is_none_or(|once| std::mem::replace(&mut once.told, true));
            if !told {
                self.stays(why);
            }
            return !told;
        }
        // Who has begun to say something may be about to say more to it.
        if !self.composer.files.iter().all(File::ready) || self.saying && !self.note_is_heard() {
            return false;
        }
        let after = once.after;
        self.composer.once = None;
        // It answers nothing that was asked meanwhile, and takes nobody along
        // who went to read further up.
        let (asks, follow) = (self.open_ask().is_some(), self.follow);
        let went = self.send(after || asks);
        if went && asks {
            self.composer.warning = Some(WAITS.to_owned());
        } else if let Some(why) = self.composer.warning.clone().filter(|_| !went) {
            // One that was to begin another conversation, and cannot now.
            self.stays(why);
        }
        self.follow &= follow;
        if !follow {
            self.place.rising.stays_down();
        }
        self.composer.keep();
        true
    }

    /// Has it said where this chat is out of sight that the message has not
    /// gone, and why.
    fn stays(&mut self, why: String) {
        self.wants.push(Want::Stays { computer: self.route.name().to_owned(), terminal: self.terminal, why });
    }

    /// Sends file `at` of the field on its way once more, from its beginning:
    /// nobody knows how much of it is good where it broke off. It goes as it
    /// is by now.
    pub(super) fn try_file(&mut self, at: usize) {
        let Some(file) = self.composer.files.get_mut(at).filter(|file| file.failed.is_some()) else { return };
        let Some(meta) = std::fs::metadata(&file.path).ok().filter(std::fs::Metadata::is_file) else {
            file.failed = Some("It is no longer there".into());
            return;
        };
        (file.bytes, file.id, file.sent, file.asking) = (meta.len(), None, 0, None);
        file.failed = crate::app::attached::admit(&[], file).err();
        if file.failed.is_some() {
            return;
        }
        if let Some(once) = &mut self.composer.once {
            once.told = false;
        }
        self.composer.warning = None;
        self.say_file(at);
    }

    /// Every one that did not get there.
    pub(super) fn try_files(&mut self) {
        (0..self.composer.files.len()).for_each(|at| self.try_file(at));
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::super::asking::tests::heard::{chat, hears, tells};
    use super::*;
    use crate::chat::js::J;

    /// A chat with two files of this computer beside its words, both on their
    /// way.
    fn writes(name: &str) -> (Talk, PathBuf) {
        let folder = std::env::temp_dir().join(format!("moonship-once-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut talk = chat();
        let files = ["orbit.txt", "notes.txt"].map(|name| {
            std::fs::write(folder.join(name), "0123456789").unwrap();
            folder.join(name).to_string_lossy().into_owned()
        });
        talk.attach(&files);
        talk.composer.set("Look at these");
        (talk, folder)
    }

    /// What was asked of the kind `what` and is not answered.
    fn asked(talk: &Talk, what: &str) -> Vec<J> {
        talk.asked.iter().filter(|(_, request)| request.str("do") == Some(what)).map(|(_, request)| request.clone()).collect()
    }

    /// The program takes the next file, or the next part of one, or says why
    /// it does not.
    fn answers(talk: &mut Talk, what: &str, with: Result<&str, &str>) {
        let key = asked(talk, what)[0].str("key").unwrap().to_owned();
        hears(talk, &[match with {
            Ok(more) => format!(r#"{{"re":"{key}","ok":true,{more}}}"#),
            Err(why) => format!(r#"{{"re":"{key}","error":"{why}"}}"#),
        }]);
    }

    fn says(talk: &Talk) -> Option<(String, Press)> {
        talk.composer.once_says()
    }

    /// Send while files are on their way keeps the message where it is and
    /// says so; it goes once, whole, when the last of them is there.
    #[test]
    fn a_message_goes_by_itself_once_its_files_are_there() {
        let (mut talk, folder) = writes("goes");
        assert!(!talk.send(false) && !talk.sends_once_ready());
        assert_eq!((talk.composer.text(), asked(&talk, "send").len()), ("Look at these", 0));
        assert_eq!(says(&talk), Some(("Goes by itself once its 2 files are there.".into(), Press::DontSend)));
        assert_eq!(talk.composer.warning, None);
        answers(&mut talk, "file", Ok(r#""file":"f1""#));
        answers(&mut talk, "part", Ok(r#""got":10"#));
        assert!(!talk.sends_once_ready());
        assert_eq!(says(&talk).map(|(words, _)| words).as_deref(), Some("Goes by itself once one more file is there."));
        // Pressed once more meanwhile it is one message still.
        assert!(!talk.send(true));
        answers(&mut talk, "file", Ok(r#""file":"f2""#));
        assert!(!talk.sends_once_ready());
        // The person reads further up by then, and is left there.
        talk.follow = false;
        answers(&mut talk, "part", Ok(r#""got":10"#));
        assert!(talk.sends_once_ready() && !talk.sends_once_ready());
        let sent = asked(&talk, "send");
        assert_eq!((sent.len(), sent[0].str("text"), sent[0].arr("files").len(), sent[0].str("when")), (1, Some("Look at these"), 2, Some("after")));
        assert!(talk.composer.empty() && says(&talk).is_none() && !talk.follow);
        let _ = std::fs::remove_dir_all(folder);
    }

    /// Who writes on, or takes a file off, sends anew; Don't Send leaves all
    /// as it stands.
    #[test]
    fn what_is_changed_meanwhile_does_not_go_by_itself() {
        type Changes = fn(&mut Talk);
        let changes: [Changes; 4] = [
            |talk| assert!(talk.composer.editor.insert(" first")),
            |talk| talk.dock_press(Press::Unfile(1)),
            |talk| talk.composer.quotes.push(Quote { from: "Terminal 3".into(), text: "ok".into(), ..Quote::default() }),
            |talk| talk.dock_press(Press::DontSend),
        ];
        for (at, change) in changes.into_iter().enumerate() {
            let (mut talk, folder) = writes(&format!("changed-{at}"));
            talk.send(false);
            assert!(says(&talk).is_some());
            change(&mut talk);
            talk.sends_once_ready();
            assert!(says(&talk).is_none() && !talk.composer.empty(), "{at}");
            for (id, what) in [("f1", "file"), ("f2", "file"), ("", "part"), ("", "part")] {
                let more = if what == "file" { format!(r#""file":"{id}""#) } else { r#""got":10"#.into() };
                // Of one that was taken off nothing is sent any more.
                if !asked(&talk, what).is_empty() {
                    answers(&mut talk, what, Ok(&more));
                }
            }
            talk.sends_once_ready();
            assert!(asked(&talk, "send").is_empty() && !talk.composer.empty(), "{at}");
            let _ = std::fs::remove_dir_all(folder);
        }
    }

    /// What was asked meanwhile is not answered by it: it waits its turn.
    #[test]
    fn one_that_goes_under_a_question_waits_its_turn() {
        let (mut talk, folder) = writes("asks");
        talk.send(false);
        let card = r#""of":"allow","title":"Run this?","code":"ls","choices":[{"id":"yes","name":"Allow","main":true},{"id":"no","name":"Don’t Allow","no":true}]"#;
        hears(&mut talk, &tells("a1", card, "open"));
        for (id, what) in [("f1", "file"), ("f2", "file"), ("", "part"), ("", "part")] {
            let more = if what == "file" { format!(r#""file":"{id}""#) } else { r#""got":10"#.into() };
            answers(&mut talk, what, Ok(&more));
        }
        assert!(talk.sends_once_ready());
        assert_eq!(asked(&talk, "send")[0].str("when"), Some("after"));
        assert!(asked(&talk, "answer").is_empty() && talk.composer.warning.as_deref() == Some(WAITS));
        let _ = std::fs::remove_dir_all(folder);
    }

    /// Both files get there.
    fn get_there(talk: &mut Talk) {
        for (what, more) in [("file", r#""file":"f1""#), ("file", r#""file":"f2""#), ("part", r#""got":10"#), ("part", r#""got":10"#)] {
            answers(talk, what, Ok(more));
        }
    }

    /// One that was to begin another conversation and cannot by the time its
    /// files are there stays, and says so where one is by then.
    #[test]
    fn one_that_cannot_begin_a_conversation_by_then_says_so() {
        let (mut talk, folder) = writes("anew");
        hears(&mut talk, &[r#"{"set":[{"id":"u1","kind":"user","text":"Mend the parser","state":"sent"}]}"#.into(), r#"{"state":{"can":["anew"]}}"#.into()]);
        talk.composer.anew = true;
        assert!(!talk.send(false) && says(&talk).is_some());
        // The agent goes on by itself meanwhile.
        hears(&mut talk, &[r#"{"state":{"can":["anew"],"phase":"working"}}"#.into()]);
        get_there(&mut talk);
        assert!(talk.sends_once_ready() && !talk.sends_once_ready());
        assert!(asked(&talk, "send").is_empty() && talk.composer.anew && talk.composer.text() == "Look at these");
        assert!(matches!(talk.wants.as_slice(), [Want::Stays { terminal: 1, why, .. }] if Some(why) == talk.composer.warning.as_ref()), "{:?}", talk.wants);
        let _ = std::fs::remove_dir_all(folder);
    }

    /// Who has begun to say something as the last of the files gets there is
    /// waited for: with nothing understood the message goes as it was. Words
    /// that are heard are a part of it, and call it off as typed ones do.
    #[test]
    fn it_does_not_go_without_what_is_being_said_to_it() {
        for (at, words) in ["and at the bench", ""].into_iter().enumerate() {
            let (mut talk, folder) = writes(&format!("said-{at}"));
            talk.send(false);
            talk.begins_saying(false);
            get_there(&mut talk);
            assert!(!talk.sends_once_ready() && asked(&talk, "send").is_empty());
            assert_eq!(says(&talk).map(|(words, _)| words).as_deref(), Some("Its files are there: it goes by itself unless you say more."));
            talk.hears_in().heard = Some(crate::app::voice::Shown { text: words.into(), ..Default::default() });
            assert_eq!((talk.sends_once_ready(), says(&talk).is_none()), (!words.is_empty(), !words.is_empty()), "{words:?}");
            talk.shows_nothing_said();
            assert!(talk.lands(words, false));
            talk.ends_saying();
            talk.sends_once_ready();
            assert!(says(&talk).is_none() && talk.composer.text().ends_with(words));
            assert_eq!(asked(&talk, "send").len(), usize::from(words.is_empty()), "{words:?}");
            let _ = std::fs::remove_dir_all(folder);
        }
    }

    /// A file that did not get there holds the message up and says why, once
    /// more where the person is elsewhere; Try Again sends that file alone,
    /// from its beginning, and then the message goes.
    #[test]
    fn a_file_that_did_not_get_there_is_tried_again_and_the_message_goes() {
        let (mut talk, folder) = writes("again");
        talk.send(false);
        answers(&mut talk, "file", Ok(r#""file":"f1""#));
        answers(&mut talk, "part", Err("The disk is full."));
        assert!(talk.sends_once_ready() && !talk.sends_once_ready());
        assert_eq!(says(&talk), Some(("orbit.txt did not get there: The disk is full.".into(), Press::TryFiles)));
        assert!(matches!(talk.wants.as_slice(), [Want::Stays { terminal: 1, why, .. }] if why.starts_with("orbit.txt ")), "{:?}", talk.wants);
        std::fs::write(folder.join("orbit.txt"), "01234567890123456789").unwrap();
        talk.dock_press(Press::TryFiles);
        let begun = asked(&talk, "file");
        assert_eq!(begun.iter().map(|request| (request.str("name"), request.num("bytes"))).collect::<Vec<_>>(), [(Some("notes.txt"), Some(10.)), (Some("orbit.txt"), Some(20.))]);
        for (what, more) in [("file", r#""file":"f2""#), ("file", r#""file":"f3""#), ("part", r#""got":10"#), ("part", r#""got":20"#)] {
            answers(&mut talk, what, Ok(more));
        }
        assert!(talk.sends_once_ready());
        assert_eq!(asked(&talk, "send").first().map(|sent| J::Arr(sent.arr("files").to_vec()).text()).as_deref(), Some(r#"["f3","f2"]"#));
        // One that is gone from this computer says that.
        let (mut talk, gone) = writes("gone");
        talk.send(false);
        answers(&mut talk, "file", Err("The disk is full."));
        std::fs::remove_file(gone.join("orbit.txt")).unwrap();
        talk.dock_press(Press::TryFile(0));
        assert_eq!(says(&talk).map(|(words, _)| words).as_deref(), Some("orbit.txt did not get there: It is no longer there."));
        for folder in [folder, gone] {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
}

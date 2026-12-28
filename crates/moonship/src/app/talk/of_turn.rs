//! What a turn changed in one file, as the file's name under the turn is
//! pressed: read where Changes reads it, from the repository the file is in,
//! between the trees the turn began and ended with.

use super::feed::{self, Act};
use super::feed::changed::{self, File, Files, How, Shown, State};
use super::model::{Conversation, Item};
use super::takeback::Ask;
use super::view::{Talk, Want};
use crate::app::changes;
use crate::chat::js::J;
use crate::review::{Call, in_words, unkept};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// How long it may take until the turn says that it is read.
const SLOW: Duration = Duration::from_millis(300);
/// Why there is nothing to show of one.
const ELSEWHERE: &str = "The repository of this file is no longer in this project.";
const UNKEPT: &str = "What this turn changed is no longer kept.";

/// Those on their way.
#[derive(Default)]
pub(super) struct Reads {
    all: Vec<Read>,
    /// How the conversation stood as the files that are open were compared
    /// with what it says of them.
    seen: u64,
}

struct Read {
    turn: String,
    file: File,
    since: Instant,
    told: Receiver<Result<String, &'static str>>,
}

/// The files that a turn changed, with those it is shown as one with.
pub(super) fn files_of(conv: &Conversation, turn: &str) -> Option<Files> {
    let turns: Vec<&Item> = feed::together(conv, turn).iter().filter_map(|id| conv.get(id)).collect();
    changed::files(&turns)
}

impl Talk {
    /// What changed in a file of a turn comes under the names, in the place
    /// of another's, or goes again.
    pub(super) fn press_changed(&mut self, turn: &str, n: usize) {
        let Some(file) = files_of(&self.conv, turn).and_then(|files| files.named.into_iter().nth(n)) else { return };
        if self.opened.file.get(turn).is_some_and(|shown| shown.file.same(&file)) {
            self.opened.file.remove(turn);
        } else {
            self.opened.whole.remove(&changed::id(turn));
            self.want_file(turn, file, State::Asked);
        }
        self.opened.rev += 1;
        self.hold_pressed(&Act::File(turn.to_owned(), n));
    }

    /// The way to file `n` of a turn from the folder of the chat, or all of it
    /// where it is in another repository; and whether it is still there.
    pub fn file_of_turn(&self, turn: &str, n: usize) -> Option<(String, bool)> {
        let file = files_of(&self.conv, turn)?.named.into_iter().nth(n)?;
        let of = file.part.folder.trim_end_matches('/');
        let own = of.is_empty() || std::path::Path::new(self.conv.folder()).starts_with(of);
        Some((if own { file.path } else { format!("{of}/{}", file.path) }, file.how != How::Gone))
    }

    /// The last turn that changed the file at a whole path, and which of its
    /// files that is.
    pub fn changed_last(&self, whole: &str) -> Option<(String, usize)> {
        let folder = self.folder();
        let is = |file: &File| {
            let of = if file.part.folder.is_empty() { folder } else { file.part.folder.trim_end_matches('/') };
            whole.strip_prefix(of).and_then(|rest| rest.strip_prefix('/')) == Some(file.path.as_str())
        };
        let turns = self.conv.items.iter().rev().filter(|item| item.kind == "turn");
        turns.take(200).find_map(|turn| Some((turn.id.clone(), files_of(&self.conv, &turn.id)?.named.iter().position(is)?)))
    }

    fn want_file(&mut self, turn: &str, file: File, state: State) {
        self.wants.push(Want::Takeback(Ask::File { terminal: self.terminal, turn: turn.to_owned(), file: file.clone() }));
        self.opened.file.insert(turn.to_owned(), Shown { file, state });
    }

    /// Reads it, by what `call` asks the chat's computer for: none where the
    /// project has the repository no more.
    pub fn read_file(&mut self, turn: String, file: File, call: Option<Call>) {
        let (tell, told) = mpsc::channel();
        match call {
            Some(call) => {
                let (route, path, waker) = (self.route.clone(), file.path.clone(), self.waker.clone());
                let read = move || {
                    let _ = tell.send(changes::read_one(&route, call, &path));
                    waker.wake();
                };
                // One that does not begin is told as one that was lost.
                let _ = std::thread::Builder::new().name("turn-file".into()).spawn(read);
            }
            None => drop(tell.send(Err(ELSEWHERE))),
        }
        self.reads.all.retain(|one| one.turn != turn);
        self.reads.all.push(Read { turn, file, since: Instant::now(), told });
        self.waker.wake_after(SLOW + Duration::from_millis(5));
    }

    /// Takes in what was read; whether anything changed.
    pub(super) fn files_read(&mut self) -> bool {
        let mut any = self.files_go_on();
        for one in std::mem::take(&mut self.reads.all) {
            let told = match one.told.try_recv() {
                Ok(told) => told,
                Err(TryRecvError::Disconnected) => Err(changes::LOST),
                Err(TryRecvError::Empty) => {
                    if one.since.elapsed() >= SLOW
                        && let Some(shown) = self.opened.file.get_mut(&one.turn).filter(|shown| shown.state == State::Asked && shown.file == one.file)
                    {
                        shown.state = State::Slow;
                        self.opened.rev += 1;
                        any = true;
                    }
                    self.reads.all.push(one);
                    continue;
                }
            };
            any |= self.file_read(&one.turn, &one.file, told);
        }
        any
    }

    fn file_read(&mut self, turn: &str, file: &File, told: Result<String, &'static str>) -> bool {
        let Some(shown) = self.opened.file.get_mut(turn).filter(|shown| shown.file == *file) else { return false };
        shown.state = State::Told;
        let read = J::obj().with("id", changed::id(turn)).with("kind", "step").with("verb", "edit").with("what", file.path.as_str());
        let read = match told.as_deref().map(|patch| (patch, changed::lines(patch))) {
            Ok((_, Some(lines))) => read.with("diff", lines),
            Ok((_, None)) => read.with("why", file.unchanged()),
            Err(reason) if unkept(reason) => read.with("why", UNKEPT),
            Err(reason) => read.with("why", in_words(reason)),
        };
        self.conv.keep_beside(read);
        self.opened.rev += 1;
        if let Some(n) = files_of(&self.conv, turn).and_then(|files| files.named.iter().position(|one| one.same(file))) {
            self.hold_opening(&Act::File(turn.to_owned(), n));
        }
        true
    }

    /// A file that is open is read again once its turn, or one that went on
    /// with that, says that it changed further; and goes where it does not
    /// name it any more.
    fn files_go_on(&mut self) -> bool {
        if self.opened.file.is_empty() || self.reads.seen == self.conv.version() {
            return false;
        }
        self.reads.seen = self.conv.version();
        let mut any = false;
        for (turn, shown) in self.opened.file.clone() {
            let now = files_of(&self.conv, &turn).and_then(|files| files.named.into_iter().find(|one| one.same(&shown.file)));
            match now {
                Some(file) if file.part.trees == shown.file.part.trees => {}
                // What stands there stays until the new one comes.
                Some(file) => self.want_file(&turn, file, shown.state),
                None => {
                    self.opened.file.remove(&turn);
                    self.opened.rev += 1;
                    any = true;
                }
            }
        }
        any
    }
}

#[cfg(test)]
#[cfg(target_os = "linux")]
mod tests {
    use super::super::asking::tests::heard::{chat, hears};
    use super::super::feed::{Body, words};
    use super::super::view::Hit;
    use super::*;

    /// A turn that is over, with the trees it lies between and its files.
    fn told(n: usize, trees: (&str, &str), files: &[&str]) -> String {
        let named: Vec<String> = files.iter().map(|path| format!(r#"{{"path":"{path}","add":1,"del":1}}"#)).collect();
        format!(
            r#"{{"n":{n},"set":[{{"id":"t1","kind":"turn","at":2,"began":1000,"ms":2000,"end":"done","files":{},"add":2,"del":2,"named":[{}],"checkpoint":{{"before":"{}","after":"{}"}}}},{{"id":"x1","kind":"text","turn":"t1","at":4,"text":"Mended."}}]}}"#,
            files.len(),
            named.join(","),
            trees.0,
            trees.1
        )
    }

    fn patch(line: &str) -> Result<String, &'static str> {
        Ok(format!("diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1 +1 @@\n-one\n+{line}\n"))
    }

    /// The files that were asked for since the last time, each with the tree it
    /// ends in.
    fn asked(talk: &mut Talk) -> Vec<(File, String)> {
        std::mem::take(&mut talk.wants).into_iter().filter_map(|want| if let Want::Takeback(Ask::File { file, .. }) = want { Some((file.clone(), file.part.trees?.1)) } else { None }).collect()
    }

    /// What stands under the names, and which of those is open.
    fn under(talk: &mut Talk) -> (Vec<String>, Option<String>) {
        let rows = &talk.rows(700.).rows;
        let open = rows.iter().find(|row| matches!(row.body, Body::Named { open: true, .. })).map(words);
        (rows.iter().filter(|row| matches!(row.body, Body::Change { .. } | Body::Thought { .. })).map(|row| words(row).lines().last().unwrap_or_default().to_owned()).collect(), open)
    }

    #[test]
    fn a_file_leads_to_the_last_turn_that_changed_it() {
        let mut talk = chat();
        hears(&mut talk, &[told(2, ("b1", "a1"), &["a.rs", "src/b.rs"]), told(3, ("b2", "a2"), &["src/b.rs"]).replace("\"t1\"", "\"t2\"").replace("x1", "x2")]);
        let folder = talk.folder().to_owned();
        let last = |path: &str| talk.changed_last(&format!("{folder}/{path}")).map(|(turn, n)| format!("{turn} {n}"));
        assert_eq!([last("a.rs"), last("src/b.rs"), last("b.rs")], [Some("t1 0".into()), Some("t2 0".into()), None]);
    }

    #[test]
    fn a_file_is_read_as_it_is_pressed_and_only_the_one_pressed_last_is_shown() {
        let mut talk = chat();
        hears(&mut talk, &[told(2, ("b1", "a1"), &["a.rs", "b.rs"])]);
        let press = |talk: &mut Talk, n: usize| talk.press(&Hit::Act(Act::File("t1".into(), n)));
        press(&mut talk, 0);
        let first = asked(&mut talk).pop().unwrap();
        assert_eq!((first.0.path.as_str(), first.1.as_str(), under(&mut talk)), ("a.rs", "a1", (vec![], Some("a.rs +1 −1".into()))));
        // Another before that came: what comes of the first is not shown.
        press(&mut talk, 1);
        let second = asked(&mut talk).pop().unwrap();
        assert!(!talk.file_read("t1", &first.0, patch("of a")) && talk.file_read("t1", &second.0, patch("of b")));
        assert_eq!(under(&mut talk), (vec!["1 + of b".into()], Some("b.rs +1 −1".into())));
        // It goes with another press, and nothing is asked for.
        press(&mut talk, 1);
        assert_eq!((under(&mut talk), asked(&mut talk).len()), ((vec![], None), 0));
        // Why it cannot be read stands in its place.
        press(&mut talk, 0);
        assert!(talk.file_read("t1", &first.0, Err(changes::LOST)));
        assert_eq!(under(&mut talk).0, [in_words(changes::LOST)]);
        // With the key that opens links it is Changes, at that file.
        asked(&mut talk);
        talk.press(&Hit::Act(Act::File("t1".into(), 1)).elsewhere());
        let there = talk.wants.iter().find_map(|want| if let Want::Takeback(Ask::Turn { parts, at, .. }) = want { Some((parts.len(), at.clone().unwrap().path)) } else { None });
        assert_eq!(there, Some((1, "b.rs".into())));
    }

    /// Work it had left going comes back, and changes more: what stands open
    /// stays until the new is there, and goes where its file is as it was.
    #[test]
    fn a_file_that_stands_open_is_read_again_as_its_turn_changes_more() {
        let mut talk = chat();
        hears(&mut talk, &[told(2, ("b1", "a1"), &["a.rs", "b.rs"])]);
        talk.press(&Hit::Act(Act::File("t1".into(), 0)));
        let (file, _) = asked(&mut talk).pop().unwrap();
        assert!(talk.file_read("t1", &file, patch("first")) && !talk.files_go_on());
        hears(&mut talk, &[told(3, ("b1", "a2"), &["b.rs", "a.rs"])]);
        talk.files_go_on();
        let (file, tree) = asked(&mut talk).pop().unwrap();
        assert_eq!((file.path.as_str(), tree.as_str(), under(&mut talk)), ("a.rs", "a2", (vec!["1 + first".into()], Some("a.rs +1 −1".into()))));
        assert!(talk.file_read("t1", &file, patch("then")));
        assert_eq!(under(&mut talk).0, ["1 + then"]);
        hears(&mut talk, &[told(4, ("b1", "a3"), &["b.rs"])]);
        assert!(talk.files_go_on() && asked(&mut talk).is_empty());
        assert_eq!(under(&mut talk), (vec![], None));
    }
}

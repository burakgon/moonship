//! What a person wrote before its agent is there: the words a start was
//! ordered with, the files still on their way to them, and all that was
//! written while the start's folder was made ready (0.50); and, in every
//! chat, one of the messages that wait as somebody changes it, during which
//! none of them goes.

use super::{J, NOT_SENT, Talk, Who, several, unseen};
use crate::chat::drive::{Driver, UNTRUSTED, begins_with_a_path, path_words};
use crate::projects::begin::Start;

/// How a client calls itself, at most.
const NAME: usize = 80;

/// A waiting message that somebody changes: which, how they are called to
/// the others, and by what name their client said hello.
#[derive(Debug)]
pub(super) struct Edited {
    id: String,
    by: String,
    who: String,
}

impl Edited {
    pub(super) fn id(&self) -> &String {
        &self.id
    }
}

fn no(by: &str) -> String {
    format!("It is being changed on {by}.")
}

/// Why none of what waits goes while somebody has one of them in their field.
pub(super) const CHANGED: &str = "Nothing goes while one of them is being changed.";

/// Whether `item` goes by itself: a command to the agent is one only at the
/// beginning of a message, and a scheduled task's words are its run's.
fn alone(item: &J) -> bool {
    let command = |text: &str| text.starts_with('/') && !begins_with_a_path(text);
    item.str("text").is_some_and(|text| command(text.trim_start())) || item.get("task").is_some()
}

impl Talk {
    /// The key of the start that waits, whose conversation this is.
    pub fn begins(&self) -> Option<&str> {
        self.head.str("begin").filter(|key| !key.is_empty())
    }

    /// What waited as the program before this one ended waits for what it did,
    /// and for no word of the person: nobody stopped anything. An agent that
    /// may not begin here yet is asked about as by a message sent now.
    pub fn waits_on(&mut self) {
        self.held = None;
        self.was_held = None;
        self.edited_since = true;
    }

    /// The words that `start` was ordered with are the first of the messages,
    /// a person's by the key `key`, with its files that are here; the ones
    /// still on their way are named. One that is gone by now is said.
    pub fn begins_with(&mut self, key: &str, start: &Start) {
        if !start.says() || self.sends.contains_key(key) {
            return;
        }
        let (mut files, mut gone) = (Vec::new(), Vec::new());
        for path in &start.files {
            match self.files_of(&Who::default(), &[J::obj().with("path", path.as_str())]) {
                Ok(file) => files.extend(file),
                Err(why) => gone.push(why),
            }
        }
        let (text, unseen) = unseen::without(&start.words);
        if !text.trim().is_empty() || !files.is_empty() || !start.awaits.is_empty() {
            let id = self.new_id();
            let mut item = J::obj().with("id", id.as_str()).with("kind", "user").with("text", text).with("files", J::Arr(files)).with("key", key).with("state", "waiting");
            if unseen > 0 {
                item.set("unseen", unseen);
            }
            if !start.awaits.is_empty() {
                item.set("awaits", J::Arr(start.awaits.iter().map(|one| J::obj().with("name", one.name.as_str()).with("from", one.from.as_str())).collect()));
            }
            self.sends.insert(key.to_owned(), id);
            self.put(item);
        }
        if !gone.is_empty() {
            self.put(J::obj().with("id", "files-gone").with("kind", "note").with("tone", "bad").with("text", gone.join(" ")));
        }
    }

    /// What a no kept from the agent waits for it again, each at its place.
    pub(super) fn waits_again(&mut self) {
        let users = self.entries.iter().filter(|entry| entry.kind == "user").filter_map(|entry| self.item(&entry.id));
        for item in users.filter(|item| item.str("state") == Some("failed") && item.str("why") == Some(NOT_SENT)).collect::<Vec<_>>() {
            self.user_state(item.str("id").unwrap_or_default(), "waiting", None);
        }
    }

    /// What was said of a no after which nobody asked again, as it stands
    /// once there is nothing to choose under it any more.
    pub fn refused(&self) -> Option<J> {
        let notes = self.entries.iter().rev().filter(|entry| entry.kind == "note" && entry.id.starts_with(UNTRUSTED));
        let mut note = notes.filter_map(|entry| self.item(&entry.id)).find(|note| note.get("actions").is_some())?;
        note.remove("action");
        note.remove("actions");
        Some(note)
    }

    /// Whether something of the person's stands here that no agent has.
    pub fn owes(&self) -> bool {
        self.entries.iter().filter(|entry| entry.kind == "user").any(|entry| self.not_sent(&entry.id).is_some())
    }

    /// The file that a waiting message awaits as `name` is at `path` now.
    pub fn came_for(&mut self, name: &str, path: &str) {
        let of = |item: &&J, list: &str, key: &str, value: &str| item.arr(list).iter().any(|one| one.str(key) == Some(value));
        let waiting: Vec<J> = self.queue().iter().filter_map(|id| self.memory(id)).cloned().collect();
        // A program that begins again is told of each again.
        if waiting.iter().any(|item| of(&item, "files", "path", path)) {
            return;
        }
        let Some(mut item) = waiting.iter().find(|item| of(item, "awaits", "name", name)).cloned() else { return };
        let mut awaits = item.arr("awaits").to_vec();
        if let Some(at) = awaits.iter().position(|one| one.str("name") == Some(name)) {
            awaits.remove(at);
        }
        match self.files_of(&Who::default(), &[J::obj().with("path", path).with("name", name)]) {
            Ok(file) => item.set("files", J::Arr(item.arr("files").iter().cloned().chain(file).collect())),
            Err(why) => drop(self.put(J::obj().with("id", "files-gone").with("kind", "note").with("tone", "bad").with("text", why))),
        }
        if awaits.is_empty() { drop(item.remove("awaits")) } else { item.set("awaits", J::Arr(awaits)) }
        self.put(item);
    }

    /// The files that a waiting message still awaits, and whose they are:
    /// "Waits for photo.jpg from iPhone."
    pub(super) fn awaited(&self) -> Option<String> {
        let queue = self.queue();
        let awaits = queue.iter().filter_map(|id| self.memory(id)).map(|item| item.arr("awaits")).find(|awaits| !awaits.is_empty())?;
        let names: Vec<&str> = awaits.iter().filter_map(|one| one.str("name")).collect();
        let named = if names.len() > 3 { format!("{} files", names.len()) } else { several::named(names) };
        let from = awaits.iter().find_map(|one| one.str("from")).filter(|from| !from.is_empty()).map(|from| format!(" from {from}")).unwrap_or_default();
        Some(format!("Waits for {named}{from}."))
    }

    /// Whether what waits is not whole yet: a file of it is on its way, or
    /// somebody changes one of its messages.
    pub fn unfinished(&self) -> bool {
        self.is_edited() || self.awaited().is_some()
    }

    /// The words of all that waits, in their order, and with `files` each
    /// one's files by their paths, as an agent in its Terminal is given them.
    pub fn waiting_words(&self, files: bool) -> String {
        let queue = self.queue();
        let words = queue.iter().filter_map(|id| self.memory(id)).map(|item| {
            let text = item.str("text").unwrap_or_default().trim().to_owned();
            if files { item.arr("files").iter().fold(text, |text, file| text + &path_words(file)).trim_start().to_owned() } else { text }
        });
        words.filter(|words| !words.is_empty()).collect::<Vec<_>>().join("\n\n")
    }

    /// The files that wait here are kept where they outlive the conversation.
    pub fn keep_files(&mut self) {
        let Some(own) = crate::chat::journal::folder().map(|folder| folder.join(&self.chat)) else { return };
        for id in self.queue() {
            let Some(mut item) = self.memory(&id).cloned() else { continue };
            let mut files = item.arr("files").to_vec();
            let mut kept = false;
            for file in &mut files {
                let path = std::path::PathBuf::from(file.str("path").unwrap_or_default());
                if path.starts_with(&own)
                    && let Ok(path) = crate::uploads::keep(&path, file.str("name").unwrap_or("file"))
                {
                    file.set("path", path.display().to_string());
                    kept = true;
                }
            }
            if kept {
                item.set("files", J::Arr(files));
                self.put(item);
            }
        }
    }

    /// All that waits is one message from here on: the first, with the words
    /// of those after it in their order, an empty line between two, and their
    /// files. The keys they were sent with are its own, too. One that goes
    /// alone stays as it is, and so do those behind it.
    pub fn as_one(&mut self) {
        let mut waiting = self.lined().into_iter().filter_map(|id| self.memory(&id).cloned()).collect::<Vec<_>>().into_iter();
        let Some(mut first) = waiting.next().filter(|first| !alone(first)) else { return };
        let (id, before) = (first.str("id").unwrap_or_default().to_owned(), first.clone());
        let mut gone = Vec::new();
        for item in waiting {
            let key = item.str("key").unwrap_or_default();
            // This was done before, and not to its end.
            if !key.is_empty() && first.arr("with").iter().any(|with| with.as_str() == Some(key)) {
                gone.extend(item.str("id").map(str::to_owned));
                continue;
            }
            let text = [&first, &item].map(|item| item.str("text").unwrap_or_default().trim()).into_iter().filter(|text| !text.is_empty()).collect::<Vec<_>>().join("\n\n");
            let own = item.str("text").unwrap_or_default().trim().to_owned();
            let files: Vec<J> = first.arr("files").iter().chain(item.arr("files")).cloned().collect();
            let others = item.get("options").is_some_and(|options| first.get("options") != Some(options));
            if alone(&item) || others || item.str("by") != first.str("by") || files.len() > crate::uploads::MOST || text.len() > super::TEXT_MAX {
                break;
            }
            let with = first.arr("with").iter().cloned().chain(item.arr("with").iter().cloned()).chain((!key.is_empty()).then(|| J::from(key))).collect();
            let unseen = [&first, &item].iter().filter_map(|item| item.num("unseen")).sum::<f64>();
            let awaits: Vec<J> = first.arr("awaits").iter().chain(item.arr("awaits")).cloned().collect();
            let text = if item.arr(super::keys::SECRETS).is_empty() { text } else { text[..text.len() - own.len()].to_owned() + &self.joins_keys(&mut first, &item, own) };
            first = first.with("text", text).with("files", J::Arr(files)).with("with", J::Arr(with));
            if unseen > 0. {
                first.set("unseen", unseen);
            }
            if !awaits.is_empty() {
                first.set("awaits", J::Arr(awaits));
            }
            gone.extend(item.str("id").map(str::to_owned));
        }
        // Those after it are in it once that is on the disk. What ends the
        // program before they are gone leaves them for `finish_one`.
        if first != before && self.keep(first.clone()).is_err() {
            return;
        }
        self.remove(&gone);
        for key in first.arr("with").iter().filter_map(J::as_str) {
            self.sends.insert(key.to_owned(), id.clone());
        }
    }

    /// `{"do":"go"}`: what waits goes, in its order, whatever held it; with
    /// `"as":"one"` (0.51) as one message.
    pub(super) fn go(&mut self, request: &J, driver: &mut dyn Driver) -> Result<J, String> {
        match request.str("as") {
            None => {}
            Some("one") if self.is_edited() => return Err(CHANGED.into()),
            Some("one") => self.as_one(),
            Some(_) => return Err("What waits goes one by one, or as one.".into()),
        }
        self.held = None;
        self.goes.let_go();
        self.next(driver);
        if driver.blocked() && !self.lined().is_empty() {
            driver.waiting();
        }
        Ok(J::obj())
    }

    /// Whether somebody changes one of the messages that wait: none of them
    /// goes meanwhile.
    pub(super) fn is_edited(&self) -> bool {
        !self.edited.is_empty()
    }

    /// `{"do":"change","id","by"}`: somebody has the words of a waiting
    /// message in their field. It stays at its place, and nothing goes, until
    /// they are done (`edit`, `drop`) or put it back (`"end":true`), or their
    /// client is gone (`put_back`).
    pub(super) fn change(&mut self, who: &Who, request: &J) -> Result<J, String> {
        let item = self.waiting(request)?;
        let id = item.str("id").unwrap_or_default().to_owned();
        let named: String = request.str("by").unwrap_or(&who.by).chars().filter(|c| !c.is_control()).take(NAME).collect();
        let by = if named.trim().is_empty() { "another computer".to_owned() } else { named };
        let other = self.edited.iter().find(|edited| edited.id == id && edited.who != who.by).map(|edited| edited.by.clone());
        if request.flag("end") {
            // One that somebody else took up goes on.
            if other.is_none() {
                self.put_back(&id);
            }
            return Ok(J::obj());
        }
        if let Some(other) = other {
            return Err(no(&other));
        }
        // They have one at a time: the one before is as it was.
        for before in self.edited.iter().filter(|edited| edited.who == who.by && edited.id != id).map(|edited| edited.id.clone()).collect::<Vec<_>>() {
            self.put_back(&before);
        }
        self.edited.retain(|edited| edited.id != id);
        self.edited.push(Edited { id, by: by.clone(), who: who.by.clone() });
        self.put(item.with("changing", J::obj().with("by", by)));
        Ok(J::obj())
    }

    /// Why the client `who` may not put other words into the waiting message
    /// `id`: another changes it.
    pub(super) fn edited_elsewhere(&self, who: &Who, id: &str) -> Result<(), String> {
        self.edited.iter().find(|edited| edited.id == id && edited.who != who.by).map_or(Ok(()), |edited| Err(no(&edited.by)))
    }

    /// Whether the client `who` has the waiting message `id` in its field.
    pub fn edits(&self, who: &Who, id: &str) -> bool {
        self.edited.iter().any(|edited| edited.id == id && edited.who == who.by)
    }

    /// The waiting message `id` is as it was before somebody began to change
    /// it.
    pub fn put_back(&mut self, id: &str) {
        self.edited.retain(|edited| edited.id != id);
        self.edited_since = true;
        if let Some(mut item) = self.memory(id).filter(|item| item.get("changing").is_some()).cloned() {
            item.remove("changing");
            self.put(item);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Taker, person, request, talk};
    use super::super::{Event, J, Talk, Who};
    use crate::projects::begin::{Awaited, Start};

    fn messages(talk: &Talk) -> Vec<J> {
        talk.queue().iter().filter_map(|id| talk.item(id)).collect()
    }

    fn texts(talk: &Talk) -> Vec<String> {
        messages(talk).iter().map(|item| item.str("text").unwrap_or_default().to_owned()).collect()
    }

    fn held(talk: &Talk) -> Option<String> {
        talk.state().str("held").map(str::to_owned)
    }

    /// What `who` hears of what they ask.
    fn asks(talk: &mut Talk, who: &Who, request: &J, driver: &mut Taker) -> Result<J, String> {
        let answer = J::parse(&talk.request(who, request, driver)).unwrap();
        answer.str("error").map_or(Ok(answer.clone()), |why| Err(why.to_owned()))
    }

    fn id_of(answer: Result<J, String>) -> String {
        answer.unwrap().str("id").unwrap().to_owned()
    }

    /// A person's messages `words`, which wait for an agent that does not
    /// take any yet: their ids.
    fn waiting(talk: &mut Talk, driver: &mut Taker, words: &[&str]) -> Vec<String> {
        words.iter().map(|text| id_of(asks(talk, &person(), &J::obj().with("key", format!("k-{}", text.replace(['/', ' '], ""))).with("do", "send").with("text", *text).with("when", "after"), driver))).collect()
    }

    fn mac() -> Who {
        Who { by: "This Mac".into(), ..Who::default() }
    }

    #[test]
    fn while_somebody_changes_a_message_none_goes_and_it_keeps_its_place() {
        let mut talk = talk("changes-one");
        let mut driver = Taker::default();
        driver.leaves();
        let ids = waiting(&mut talk, &mut driver, &["one", "two", "three"]);
        let change = |id: &str, more: &str| request(&format!(r#"{{"key":"c-{id}-{}","do":"change","id":"{id}"{more}}}"#, more.len()));
        assert!(talk.state().arr("can").iter().any(|can| can.as_str() == Some("change")));
        asks(&mut talk, &person(), &change(&ids[1], r#","by":"iPhone""#), &mut driver).unwrap();
        assert_eq!(talk.item(&ids[1]).unwrap().get("changing").and_then(|by| by.str("by")), Some("iPhone"));
        assert_eq!(held(&talk).as_deref(), Some("edit"));
        // The agent may take them now: none goes, and none is pushed past.
        driver.takes();
        talk.rouse(&mut driver);
        talk.send_next(&mut driver);
        assert!(driver.sent.is_empty(), "{:?}", driver.sent);
        let now = asks(&mut talk, &person(), &request(&format!(r#"{{"key":"n","do":"now","id":"{}"}}"#, ids[0])), &mut driver);
        assert_eq!(now.unwrap_err(), "Nothing goes while one of them is being changed.");
        waiting(&mut talk, &mut driver, &["four"]);
        assert_eq!((texts(&talk), driver.sent.len()), (["one", "two", "three", "four"].map(str::to_owned).to_vec(), 0));
        // Another's hands are kept off it, whatever they would do.
        for text in [change(&ids[1], ""), request(&format!(r#"{{"key":"e","do":"edit","id":"{}","text":"mine"}}"#, ids[1]))] {
            assert_eq!(asks(&mut talk, &mac(), &text, &mut driver).unwrap_err(), "It is being changed on iPhone.");
        }
        // Done: it stands where it stood, and all of them go in order.
        asks(&mut talk, &person(), &request(&format!(r#"{{"key":"d","do":"edit","id":"{}","text":"two, slowly"}}"#, ids[1])), &mut driver).unwrap();
        assert_eq!(texts(&talk), ["one", "two, slowly", "three", "four"].map(str::to_owned));
        assert!(talk.item(&ids[1]).unwrap().get("changing").is_none() && held(&talk).is_none());
        talk.send_next(&mut driver);
        assert_eq!(driver.sent.first().map(String::as_str), Some("one"));
    }

    #[test]
    fn a_message_goes_back_as_it_was_whoever_leaves_it() {
        let mut talk = talk("changes-none");
        let mut driver = Taker::default();
        driver.leaves();
        let ids = waiting(&mut talk, &mut driver, &["one", "two"]);
        let change = |n: u32, id: &str, more: &str| request(&format!(r#"{{"key":"c-{n}","do":"change","id":"{id}"{more}}}"#));
        let changing = |talk: &Talk, id: &str| talk.item(id).unwrap().get("changing").is_some();
        // Put back by the one who took it, and by nobody else.
        asks(&mut talk, &person(), &change(1, &ids[0], ""), &mut driver).unwrap();
        asks(&mut talk, &mac(), &change(2, &ids[0], r#","end":true"#), &mut driver).unwrap();
        assert!(changing(&talk, &ids[0]) && talk.edits(&person(), &ids[0]));
        asks(&mut talk, &person(), &change(3, &ids[0], r#","end":true"#), &mut driver).unwrap();
        assert!(!changing(&talk, &ids[0]) && held(&talk).is_none());
        // One at a time for each, and the same one again by a new line of its.
        asks(&mut talk, &person(), &change(4, &ids[0], ""), &mut driver).unwrap();
        asks(&mut talk, &person(), &change(5, &ids[1], ""), &mut driver).unwrap();
        assert!(!changing(&talk, &ids[0]) && changing(&talk, &ids[1]));
        asks(&mut talk, &person(), &change(6, &ids[1], ""), &mut driver).unwrap();
        talk.put_back(&ids[1]);
        assert_eq!((texts(&talk), changing(&talk, &ids[1])), (vec!["one".to_owned(), "two".to_owned()], false));
        // Taken back, it holds nobody up any more.
        asks(&mut talk, &person(), &change(7, &ids[1], ""), &mut driver).unwrap();
        asks(&mut talk, &person(), &request(&format!(r#"{{"key":"d","do":"drop","id":"{}"}}"#, ids[1])), &mut driver).unwrap();
        driver.takes();
        talk.send_next(&mut driver);
        assert_eq!(driver.sent, ["one"]);
        // One of them that waits no more is not changed.
        assert!(asks(&mut talk, &person(), &change(8, &ids[0], ""), &mut driver).is_err());
    }

    #[test]
    fn a_file_on_its_way_is_named_and_what_awaits_it_does_not_go_without_it() {
        let mut talk = talk("awaits");
        let start = Start { agent: "chat:claude".into(), words: "Look at these".into(), awaits: ["photo.jpg", "plan.pdf"].map(|name| Awaited { name: name.into(), from: "iPhone".into() }).to_vec(), ..Start::default() };
        talk.begins_with("first", &start);
        talk.begins_with("first", &start);
        assert_eq!(texts(&talk), ["Look at these"]);
        assert_eq!(held(&talk).as_deref(), Some("Waits for photo.jpg and plan.pdf from iPhone."));
        assert!(talk.unfinished());
        // The words are changed, the files still come.
        let id = talk.queue().remove(0);
        let mut driver = Taker::default();
        driver.leaves();
        asks(&mut talk, &person(), &request(&format!(r#"{{"key":"e","do":"edit","id":"{id}","text":"Look at both"}}"#)), &mut driver).unwrap();
        let photo = std::env::temp_dir().join(format!("ms-photo-{}.jpg", std::process::id()));
        std::fs::write(&photo, "a photo").unwrap();
        // Told once more, as after its program began again, it is there once.
        for _ in 0..2 {
            talk.came_for("photo.jpg", photo.to_str().unwrap());
        }
        let item = talk.item(&id).unwrap();
        assert_eq!((item.arr("files").len(), item.arr("files")[0].str("name"), item.arr("awaits").len()), (1, Some("photo.jpg"), 1));
        assert_eq!(held(&talk).as_deref(), Some("Waits for plan.pdf from iPhone."));
        // Done without the other.
        asks(&mut talk, &person(), &request(&format!(r#"{{"key":"f","do":"edit","id":"{id}","text":"Look at it","awaits":[]}}"#)), &mut driver).unwrap();
        assert!(!talk.unfinished() && held(&talk).is_none());
        assert!(talk.waiting_words(true).starts_with(&format!("Look at it\n\n[Attached file: {}", photo.display())), "{}", talk.waiting_words(true));
        assert_eq!(talk.waiting_words(false), "Look at it");
        let _ = std::fs::remove_file(&photo);
    }

    #[test]
    fn what_a_no_kept_from_the_agent_waits_again_at_its_place() {
        let mut talk = talk("again");
        let mut driver = Taker::default();
        driver.leaves();
        let ids = waiting(&mut talk, &mut driver, &["one", "two"]);
        assert!(!talk.owes());
        talk.apply(Event::NotStarted, &mut driver);
        waiting(&mut talk, &mut driver, &["three"]);
        assert!(talk.owes() && texts(&talk) == ["three"]);
        talk.apply(Event::WaitsAgain, &mut driver);
        assert_eq!((texts(&talk), talk.owes()), (["one", "two", "three"].map(str::to_owned).to_vec(), false));
        assert!(talk.item(&ids[0]).unwrap().get("why").is_none());
    }

    #[test]
    fn all_that_waits_goes_as_one_message_and_each_key_is_answered_by_it() {
        let mut talk = talk("as-one");
        let mut driver = Taker::default();
        driver.leaves();
        let ids = waiting(&mut talk, &mut driver, &["one", "two", "three", "/review", "four"]);
        talk.as_one();
        // A command to the agent is one at the beginning alone.
        assert_eq!(texts(&talk), ["one\n\ntwo\n\nthree", "/review", "four"]);
        assert_eq!(talk.queue(), [&ids[0], &ids[3], &ids[4]].map(String::as_str));
        // Cut off in the middle of it and done once more, it is the same.
        let first = talk.item(&ids[0]).unwrap();
        talk.put(J::obj().with("id", "i-late").with("kind", "user").with("text", "three").with("key", "k-three").with("state", "waiting").with("at", 1.5).with("files", Vec::new()).with("by", first.str("by").unwrap_or_default()));
        talk.as_one();
        assert_eq!(texts(&talk), ["one\n\ntwo\n\nthree", "/review", "four"]);
        // Asked again whether it was taken, the client hears that it was, also
        // of the program that has the conversation next.
        talk.keys.clear();
        for key in ["k-one", "k-two", "k-three"] {
            let again = asks(&mut talk, &person(), &J::obj().with("key", key).with("do", "send").with("text", "").with("when", "after"), &mut driver);
            assert_eq!(id_of(again), ids[0], "{key}");
        }
    }

    /// By hand it is the same (0.51), whatever held them: with their files,
    /// those on their way too, and not while somebody changes one.
    #[test]
    fn the_person_sends_all_that_waits_as_one_message() {
        let mut talk = talk("go-as-one");
        let mut driver = Taker::default();
        driver.turns = true;
        asks(&mut talk, &person(), &request(r#"{"key":"w","do":"send","text":"work"}"#), &mut driver).unwrap();
        let ids = waiting(&mut talk, &mut driver, &["one", "two", "/etc/hosts is wrong", "/review", "three"]);
        let awaiting = talk.item(&ids[1]).unwrap().with("awaits", J::Arr(vec![J::obj().with("name", "photo.jpg").with("from", "iPhone")]));
        talk.put(awaiting);
        assert!(talk.state().arr("can").iter().any(|can| can.as_str() == Some("together")));
        let go = |more: &str| request(&format!(r#"{{"key":"g{}","do":"go"{more}}}"#, more.len()));
        asks(&mut talk, &person(), &request(&format!(r#"{{"key":"c","do":"change","id":"{}"}}"#, ids[0])), &mut driver).unwrap();
        assert_eq!(asks(&mut talk, &person(), &go(r#","as":"one""#), &mut driver), Err(super::CHANGED.to_owned()));
        asks(&mut talk, &person(), &request(&format!(r#"{{"key":"d","do":"change","id":"{}","end":true}}"#, ids[0])), &mut driver).unwrap();
        assert!(asks(&mut talk, &person(), &go(r#","as":"two""#), &mut driver).is_err());
        assert_eq!(texts(&talk).len(), 5);
        // While a turn runs they wait for its end together.
        asks(&mut talk, &person(), &go(r#", "as":"one""#), &mut driver).unwrap();
        assert_eq!(texts(&talk), ["one\n\ntwo\n\n/etc/hosts is wrong", "/review", "three"]);
        assert_eq!(talk.item(&ids[0]).unwrap().arr("awaits").len(), 1);
        assert_eq!(driver.sent, ["work"]);
    }
}

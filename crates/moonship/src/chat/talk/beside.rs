//! What a request gives beside the choices of a question (0.51): notes, and
//! files, looked over before anything of the answer counts.

use super::*;
use crate::chat::beside::MOST;

const NONE_HERE: &str = "This agent takes no notes and no files with an answer.";

impl Talk {
    /// The `notes` and the `files` that go with the answers to the card `ask`,
    /// each by the id of its question; neither where there is none. A list of
    /// files that says no question goes with the first that is answered.
    pub(super) fn beside(&mut self, who: &Who, ask: &J, request: &J) -> Result<Vec<(&'static str, J)>, String> {
        let none = |what: &str| request.get(what).is_none_or(|all| all.as_arr().is_empty() && all.members().is_empty());
        if none("notes") && none("files") {
            return Ok(Vec::new());
        }
        if !ask.flag("notes") {
            return Err(NONE_HERE.into());
        }
        let asked: Vec<&str> = ask.arr("questions").iter().filter_map(|question| question.str("id")).collect();
        let of = |what: &str| request.get(what).map(J::members).unwrap_or_default();
        if of("notes").iter().chain(of("files")).any(|(id, _)| !asked.contains(&id.as_str())) {
            return Err("There is no such question.".into());
        }
        let answered = |id: &&&str| of("answers").iter().any(|(given, said)| given == **id && !said.as_arr().is_empty());
        let first = asked.iter().find(answered).or(asked.first()).copied();
        let (mut notes, mut files, mut long) = (J::obj(), J::obj(), 0);
        for (id, words) in of("notes") {
            // As they were written: whoever sent them knows them by that.
            let words = words.as_str().ok_or("Notes are words.")?;
            long += words.len();
            if !words.trim().is_empty() {
                notes.set(id, words);
            }
        }
        if long > TEXT_MAX {
            return Err(TOO_MUCH.into());
        }
        let loose = request.arr("files");
        let given: Vec<(&str, &[J])> = if loose.is_empty() { of("files").iter().map(|(id, all)| (id.as_str(), all.as_arr())).collect() } else { first.map(|id| (id, loose)).into_iter().collect() };
        if given.iter().any(|(_, all)| all.len() > MOST) {
            return Err(format!("An answer takes up to {MOST} files."));
        }
        for (id, all) in given {
            let all = self.files_of(who, all)?;
            if !all.is_empty() {
                files.set(id, J::Arr(all));
            }
        }
        Ok([("notes", notes), ("files", files)].into_iter().filter(|(_, given)| !given.members().is_empty()).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Taker, Tried, person, request, talk};
    use super::*;

    /// A chat whose agent asks two questions at once.
    fn asked(name: &str) -> (Tried, Taker) {
        let mut talk = talk(name);
        let question = |id: &str| J::obj().with("id", id).with("title", "Which?").with("own", true).with("choices", J::Arr(vec![J::obj().with("id", "a").with("name", "A")]));
        let card = J::obj().with("id", "a1").with("kind", "ask").with("of", "choose").with("title", "Which?").with("questions", J::Arr(vec![question("q1"), question("q2")]));
        talk.put(card.with("notes", true).with("state", "open"));
        (talk, Taker::default())
    }

    fn file(talk: &Tried, name: &str, bytes: &[u8]) -> String {
        let path = talk.1.join(name);
        std::fs::write(&path, bytes).unwrap();
        path.display().to_string()
    }

    fn picture() -> Vec<u8> {
        let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        bytes.extend([0, 0, 0, 4, 0, 0, 0, 3, 8, 6, 0, 0, 0]);
        bytes
    }

    #[test]
    fn notes_and_files_go_with_the_choices_and_stand_on_the_card_as_they_were_given() {
        let (mut talk, mut driver) = asked("beside");
        let (sketch, log) = (file(&talk, "my sketch.png", &picture()), file(&talk, "run.log", b"ok"));
        let given = format!(r#"{{"key":"k1","do":"answer","ask":"a1","answers":{{"q1":["a"],"q2":[]}},"notes":{{"q1":" a deep one\n","q2":"  "}},"files":{{"q2":[{{"path":"{log}"}}],"q1":[{{"path":"{sketch}","name":"sketch.png"}}]}}}}"#);
        let said = talk.request(&person(), &request(&given), &mut driver);
        assert!(said.contains(r#""ok":true"#), "{said}");
        let answer = talk.item("a1").unwrap().get("answer").cloned().unwrap();
        assert_eq!(answer.get("notes").map(J::text).as_deref(), Some(r#"{"q1":" a deep one\n"}"#));
        let files = answer.get("files").unwrap();
        assert_eq!((files.arr("q1")[0].str("name"), files.arr("q1")[0].num("w"), files.arr("q2")[0].str("name")), (Some("sketch.png"), Some(4.0), Some("run.log")));
        // The agent's end has the same.
        assert_eq!(driver.answered.len(), 1);
        assert_eq!(crate::chat::beside::told(&driver.answered[0], "q1").unwrap(), format!("a deep one\n\nAttached image: \"{sketch}\""));
        assert_eq!(crate::chat::beside::told(&driver.answered[0], "q2").unwrap(), format!("Attached file: \"{log}\""));
        // The picture can be looked at on the card, by its number of all.
        let shown = talk.request(&person(), &request(r#"{"key":"k2","do":"picture","id":"a1","n":0,"from":0}"#), &mut driver);
        assert!(shown.contains(r#""type":"image/png""#) && shown.contains(r#""data":"iVBORw0KGgo"#), "{shown}");
        assert!(talk.request(&person(), &request(r#"{"key":"k3","do":"picture","id":"a1","n":1,"from":0}"#), &mut driver).contains(pictures::GONE));
    }

    /// A client that says of no question goes by what it was asked first.
    #[test]
    fn a_plain_list_of_files_goes_with_the_first_question_that_is_answered() {
        for (at, (answers, with)) in [(r#"{"q1":[],"q2":["a"]}"#, "q2"), (r#"{"q2":["a"],"q1":["a"]}"#, "q1"), ("{}", "q1")].into_iter().enumerate() {
            let (mut talk, mut driver) = asked(&format!("beside-list-{at}"));
            let log = file(&talk, "run.log", b"ok");
            let said = talk.request(&person(), &request(&format!(r#"{{"key":"k1","do":"answer","ask":"a1","answers":{answers},"files":[{{"path":"{log}"}}]}}"#)), &mut driver);
            assert!(said.contains(r#""ok":true"#), "{said}");
            let files = driver.answered[0].get("files").unwrap();
            assert_eq!(files.members().iter().map(|(id, all)| (id.as_str(), all.as_arr().len())).collect::<Vec<_>>(), [(with, 1)], "{answers}");
        }
    }

    #[test]
    fn what_cannot_go_with_an_answer_is_said_before_anything_of_it_counts() {
        let (mut talk, mut driver) = asked("beside-not");
        let log = file(&talk, "run.log", b"ok");
        let eleven = vec![format!(r#"{{"path":"{log}"}}"#); 11].join(",");
        let long = "a".repeat(TEXT_MAX + 1);
        for (n, (with, why)) in [
            (r#""notes":{"q3":"x"}"#.to_owned(), "There is no such question."),
            (r#""files":{"q3":[]}"#.to_owned(), "There is no such question."),
            (r#""notes":{"q1":4}"#.to_owned(), "Notes are words."),
            (format!(r#""notes":{{"q1":"{long}"}}"#), TOO_MUCH),
            (format!(r#""files":[{eleven}]"#), "An answer takes up to 10 files."),
            (format!(r#""files":{{"q2":[{eleven}]}}"#), "An answer takes up to 10 files."),
            (r#""files":["f9"]"#.to_owned(), "A file is not uploaded."),
            (r#""files":[{"path":"/no/such.log","name":"such.log"}]"#.to_owned(), "such.log is no longer there."),
        ]
        .into_iter()
        .enumerate()
        {
            let said = talk.request(&person(), &request(&format!(r#"{{"key":"n{n}","do":"answer","ask":"a1","answers":{{"q1":["a"]}},{with}}}"#)), &mut driver);
            assert!(said.contains(why), "{why}: {}", said.chars().take(300).collect::<String>());
            assert_eq!((talk.item("a1").unwrap().str("state"), driver.answered.len()), (Some("open"), 0), "{why}");
        }
        // Another agent takes none; what is empty is nothing.
        let mut card = talk.item("a1").unwrap();
        card.remove("notes");
        talk.put(card);
        let with = |key: &str, with: &str| request(&format!(r#"{{"key":"{key}","do":"answer","ask":"a1","answers":{{"q1":["a"]}},{with}}}"#));
        assert!(talk.request(&person(), &with("other", r#""notes":{"q1":"x"}"#), &mut driver).contains(NONE_HERE));
        assert!(talk.request(&person(), &with("empty", r#""notes":{},"files":[]"#), &mut driver).contains(r#""ok":true"#));
        assert!(driver.answered[0].get("notes").is_none() && driver.answered[0].get("files").is_none());
    }
}

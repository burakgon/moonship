//! What Claude asks the person itself (`AskUserQuestion`): the card of all its
//! questions at once, what Claude is told of the answer, and the card of one
//! that its own record has. An answer is told by each question's own words:
//! what was chosen in `answers`, and in `annotations` (2.1.358) the notes
//! beside that, which Claude is given with it word for word.

use crate::chat::beside;
use crate::chat::js::J;

/// What names the choice at `at` of a question: nothing a person would
/// write as an answer of their own, as the number alone may be one.
pub fn choice_id(at: usize) -> String {
    format!("choice-{}", at + 1)
}

fn question_id(at: usize) -> String {
    format!("q{}", at + 1)
}

/// The most of what shows a choice that goes with it, in bytes.
pub(super) const PREVIEW_MOST: usize = 8 << 10;

/// What shows a choice: whole lines of it as far as there is room, and a line
/// that says so where there are more. None where there is nothing to see.
fn preview(text: &str) -> Option<String> {
    let text = text.trim_end();
    if text.trim().is_empty() {
        return None;
    }
    if text.len() <= PREVIEW_MOST {
        return Some(text.to_owned());
    }
    let kept = &text[..text.floor_char_boundary(PREVIEW_MOST)];
    Some(format!("{}\n…", kept.rsplit_once('\n').map_or(kept, |(lines, _)| lines)))
}

/// The card of the questions Claude asks at once. Each takes notes and files
/// beside what is chosen.
pub fn card(card: J, input: &J) -> J {
    let questions: Vec<J> = input
        .arr("questions")
        .iter()
        .enumerate()
        .map(|(n, q)| {
            let choices: Vec<J> = q
                .arr("options")
                .iter()
                .enumerate()
                .map(|(k, o)| {
                    let mut c = J::obj().with("id", choice_id(k)).with("name", o.str("label").unwrap_or_default());
                    if let Some(about) = o.str("description") {
                        c.set("about", about);
                    }
                    if let Some(preview) = o.str("preview").and_then(preview) {
                        c.set("preview", preview);
                    }
                    c
                })
                .collect();
            let mut question = J::obj().with("id", question_id(n)).with("title", q.str("question").unwrap_or_default()).with("own", true).with("choices", J::Arr(choices));
            if let Some(header) = q.str("header").map(str::trim).filter(|header| !header.is_empty()) {
                question.set("header", header);
            }
            if q.flag("multiSelect") {
                question.set("many", true);
            }
            question
        })
        .collect();
    let title = input.arr("questions").first().and_then(|q| q.str("question")).unwrap_or("A question").to_owned();
    card.with("of", "choose").with("title", title).with("questions", J::Arr(questions)).with("notes", true)
}

/// What `answer` says to the questions of `input`, as Claude takes it:
/// `answers`, the names of the choices and then words of one's own in one
/// line, and `annotations` where there are notes or files beside them. A
/// question with those alone has no answer: Claude is told that nothing was
/// chosen, and what they say.
pub fn said(input: &J, answer: &J) -> J {
    let (mut answers, mut noted) = (J::obj(), J::obj());
    for (n, question) in input.arr("questions").iter().enumerate() {
        let (id, title) = (question_id(n), question.str("question").unwrap_or_default());
        let label = |value: &str| {
            let chosen = question.arr("options").iter().enumerate().find(|(k, _)| choice_id(*k) == value);
            chosen.and_then(|(_, option)| option.str("label")).unwrap_or(value).to_owned()
        };
        let given = answer.get("answers").and_then(|all| all.get(&id)).map(J::as_arr).unwrap_or_default();
        let labels: Vec<String> = given.iter().filter_map(J::as_str).map(label).collect();
        if !labels.is_empty() {
            answers.set(title, labels.join(", "));
        }
        if let Some(words) = beside::told(answer, &id) {
            noted.set(title, J::obj().with("notes", words));
        }
    }
    let said = J::obj().with("answers", answers);
    if noted.members().is_empty() { said } else { said.with("annotations", noted) }
}

/// The card of questions that were answered, from what Claude keeps of
/// them: the names of the choices, then words of one's own, in one line, and
/// the notes and files beside them.
pub fn answered_card(card: J, told: &J) -> Option<J> {
    let said = told.get("answers").filter(|said| matches!(said, J::Obj(_)))?;
    let card = self::card(card, told);
    let (mut answers, mut notes, mut files) = (J::obj(), J::obj(), J::obj());
    for question in card.arr("questions") {
        let (id, title) = (question.str("id")?, question.str("title")?);
        let mut rest = said.str(title).unwrap_or_default().trim();
        let mut values: Vec<J> = Vec::new();
        for choice in question.arr("choices") {
            let name = choice.str("name").unwrap_or_default();
            let after = rest.strip_prefix(name).filter(|after| !name.is_empty() && (after.is_empty() || (question.flag("many") && after.starts_with(", "))));
            if let Some(after) = after {
                values.push(choice.str("id").unwrap_or_default().into());
                rest = after.trim_start_matches(", ");
            }
        }
        if !rest.is_empty() {
            values.push(rest.into());
        }
        answers.set(id, J::Arr(values));
        let noted = told.get("annotations").and_then(|all| all.get(title)).and_then(|of| of.str("notes")).unwrap_or_default();
        let (words, with) = beside::apart(noted);
        if !words.trim().is_empty() {
            notes.set(id, words);
        }
        if !with.is_empty() {
            files.set(id, J::Arr(with));
        }
    }
    let mut answer = J::obj().with("answers", answers);
    for (what, given) in [("notes", notes), ("files", files)] {
        if !given.members().is_empty() {
            answer.set(what, given);
        }
    }
    Some(card.with("state", "answered").with("answer", answer))
}

#[cfg(test)]
mod tests {
    use super::{answered_card, card, said};
    use crate::chat::js::J;

    const ASKED: &str = r#"{"questions":[{"question":"Which color?","header":"Color","options":[{"label":"Red"},{"label":"Blue, dark"}]},{"question":"Which sizes?","multiSelect":true,"options":[{"label":"Small"},{"label":"Large"}]},{"question":"When?","options":[{"label":"Now"}]}]"#;

    /// What is told to Claude, and what its own record then has of it, makes
    /// the same card again.
    #[test]
    fn notes_and_files_go_beside_what_was_chosen_and_come_back_on_the_card() {
        let asked = J::parse(&format!("{ASKED}}}")).unwrap();
        assert!(card(J::obj(), &asked).flag("notes"));
        let given = r#"{"answers":{"q1":["choice-2"],"q2":["choice-1","Medium, please"],"q3":[]},"notes":{"q1":"a deep one","q3":"once the tests pass"},"files":{"q1":[{"name":"a b.png","path":"/up/a b.png","type":"image/png"}]}}"#;
        let told = said(&asked, &J::parse(given).unwrap());
        assert_eq!(
            told.text(),
            r#"{"answers":{"Which color?":"Blue, dark","Which sizes?":"Small, Medium, please"},"annotations":{"Which color?":{"notes":"a deep one\n\nAttached image: \"/up/a b.png\""},"When?":{"notes":"once the tests pass"}}}"#
        );
        let kept = told.members().iter().fold(asked.clone(), |all, (name, said)| all.with(name, said.clone()));
        let card = answered_card(J::obj().with("id", "asked-toolu_1"), &kept).unwrap();
        assert_eq!(card.str("state"), Some("answered"));
        assert_eq!(
            card.get("answer").unwrap().text(),
            r#"{"answers":{"q1":["choice-2"],"q2":["choice-1","Medium, please"],"q3":[]},"notes":{"q1":"a deep one","q3":"once the tests pass"},"files":{"q1":[{"name":"a b.png","path":"/up/a b.png"}]}}"#
        );
    }

    /// Without any it is what it always was.
    #[test]
    fn an_answer_alone_has_nothing_beside_it() {
        let asked = J::parse(&format!("{ASKED}}}")).unwrap();
        let told = said(&asked, &J::parse(r#"{"answers":{"q1":["choice-1"],"q9":["x"]},"notes":{"q1":"  "}}"#).unwrap());
        assert_eq!(told.text(), r#"{"answers":{"Which color?":"Red"}}"#);
        let kept = J::parse(&format!(r#"{ASKED},"answers":{{"Which color?":"Red"}},"annotations":{{"Which color?":{{"preview":"+--+"}}}}}}"#)).unwrap();
        assert_eq!(answered_card(J::obj(), &kept).unwrap().get("answer").unwrap().text(), r#"{"answers":{"q1":["choice-1"],"q2":[],"q3":[]}}"#);
    }
}

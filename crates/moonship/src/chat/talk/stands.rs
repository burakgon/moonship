//! What the row of a chat says of it in every list, beside how its agent goes
//! (0.51).

use super::{J, Talk};
use crate::rows::Stands;

/// Whether anything stands in the field that `draft` was kept of: one that
/// was emptied is kept as well.
fn says(draft: &J) -> bool {
    draft.str("text").is_some_and(|text| !text.trim().is_empty()) || !draft.arr("quotes").is_empty() || !draft.arr("files").is_empty()
}

impl Talk {
    /// A draft is what stands in the field of all clients, or in the prompt of
    /// the agent's own program where its Terminal goes on with it.
    pub fn stands(&self) -> Stands {
        let there = self.told.get("unsent").is_some_and(|unsent| *unsent != J::Null);
        Stands { draft: there || self.draft.as_ref().is_some_and(says), agents: self.subagents.count() }
    }

    /// What is left of that where this program only followed the conversation
    /// and ends: the draft that is kept for the next one, without its files. A
    /// Helper's goes with it.
    pub fn leaves_behind(&self) -> Stands {
        let kept = |draft: &J| draft.str("text").is_some_and(|text| !text.trim().is_empty()) || !draft.arr("quotes").is_empty();
        Stands { draft: !self.helper && self.draft.as_ref().is_some_and(kept), agents: 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Taker, person, request, talk};
    use super::*;

    #[test]
    fn a_chat_says_whether_words_wait_in_its_field_and_how_many_sub_agents_work() {
        let (mut talk, mut driver, mut number) = (talk("stands"), Taker::default(), 0);
        assert_eq!((talk.stands(), talk.leaves_behind()), Default::default());
        let mut draft = |talk: &mut Talk, says: &str| {
            number += 1;
            let answer = talk.request(&person(), &request(&format!(r#"{{"key":"d{number}","do":"draft",{says}}}"#)), &mut driver);
            assert!(!answer.contains("error"), "{answer}");
            (talk.stands().draft, talk.leaves_behind().draft)
        };
        assert_eq!(draft(&mut talk, r#""text":"and the tests""#), (true, true));
        // Emptied it is kept too, and says nothing.
        assert_eq!(draft(&mut talk, r#""text":" \n""#), (false, false));
        // A quote alone is something; files alone go with the program.
        assert_eq!(draft(&mut talk, r#""text":"","quotes":[{"text":"the parser"}]"#), (true, true));
        assert_eq!(draft(&mut talk, r#""text":"","files":[{"name":"a.png","path":"/tmp/a.png"}]"#), (true, false));
        assert_eq!(draft(&mut talk, r#""text":"""#), (false, false));
        // What was typed in the agent's own program counts, and stays there.
        talk.told.set("unsent", J::obj().with("text", "and the docs"));
        assert_eq!((talk.stands().draft, talk.leaves_behind().draft), (true, false));
        talk.told.set("unsent", J::Null);
        assert_eq!(talk.stands(), Stands::default());
        // Its own sub-agents, not what one of them began, nor one that ended.
        let step = |id: &str, more: &str| request(&format!(r#"{{"id":"{id}","kind":"step","verb":"agent","title":"Asking a sub-agent","what":"Look",{more}}}"#));
        talk.put(step("a1", r#""state":"doing""#));
        talk.put(step("a2", r#""state":"doing","background":true"#));
        talk.put(step("a3", r#""state":"doing","in":"a1""#));
        assert_eq!((talk.stands().agents, talk.leaves_behind().agents), (2, 0));
        talk.put(step("a1", r#""state":"done""#));
        assert_eq!(talk.stands().agents, 1);
        talk.put(step("a2", r#""state":"stopped""#));
        assert_eq!(talk.stands(), Stands::default());
    }
}

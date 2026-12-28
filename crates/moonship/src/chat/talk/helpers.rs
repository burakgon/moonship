//! What an agent asks that this conversation's agent began (`moonship ask`,
//! `moonship assign`): its opener's chat tells of it beside the conversation
//! (STATE `helpers`), and the person answers it there. The Helper's own chat
//! has the question as a card; here it is an item only once it was answered,
//! as the answer is all that belongs to this conversation.

use super::{J, Talk};
use crate::chat::drive::helper::{QUESTION, asks};

impl Talk {
    /// The Helper that asks this now, by its receipt.
    pub fn helper_that_asks(&self, ask: &str) -> Option<J> {
        self.told.arr("helpers").iter().find(|helper| !ask.is_empty() && helper.str("ask") == Some(ask)).cloned()
    }

    /// What `helper` asked was answered here by `by`, with the request `key`:
    /// an item of this conversation now, and the Helper asks it no more. One
    /// that was passed over leaves none.
    pub fn helper_answered(&mut self, helper: &J, by: &str, key: &str, text: Option<&str>) {
        let ask = helper.str("ask").unwrap_or_default();
        let helpers: Vec<J> = self.told.arr("helpers").iter().map(|one| if one.str("ask") == Some(ask) { goes_on(one, text.is_some()) } else { one.clone() }).collect();
        if !helpers.is_empty() {
            self.told.set("helpers", J::Arr(helpers));
        }
        let Some(text) = text else { return };
        let mut from = J::obj().with("ask", ask);
        for part in ["agent", "name", "session", "terminal"] {
            if let Some(value) = helper.str(part) {
                from.set(part, value);
            }
        }
        let answers = J::obj().with(QUESTION, J::Arr(vec![text.into()]));
        let answer = J::obj().with("by", if by.is_empty() { "someone" } else { by }).with("answers", answers).with("key", key);
        let card = asks(helper.str("name").unwrap_or("A Helper"), helper.str("says").unwrap_or_default());
        let mut item = card.with("id", self.new_id()).with("from", from);
        if let Some(turn) = self.running.clone() {
            item.set("turn", turn);
        }
        self.put(item.with("state", "answered").with("answer", answer));
    }

    /// The answer to a request about what a Helper asked and was answered
    /// here: the same request again, or another device's later one.
    pub(super) fn helper_answered_already(&self, ask: &str, key: &str) -> Option<Result<J, String>> {
        let of = |item: &&J| item.get("from").and_then(|from| from.str("ask")) == Some(ask);
        let item = self.entries.iter().rev().filter(|entry| entry.kind == "ask").filter_map(|entry| entry.item.as_ref()).find(of)?;
        let answer = item.get("answer")?;
        if answer.str("key") == Some(key) {
            return Some(Ok(J::obj()));
        }
        Some(Err(format!("{} answered it already.", answer.str("by").unwrap_or("someone"))))
    }
}

/// The same Helper once it was answered, until the Core tells how it stands.
fn goes_on(helper: &J, answered: bool) -> J {
    let mut told = J::obj();
    for (name, value) in helper.members() {
        if !matches!(name.as_str(), "says" | "ask") {
            told.set(name, value.clone());
        }
    }
    told.set("at", if answered { "works" } else { "stopped" });
    told
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Taker, person, request, talk};
    use super::*;
    use crate::chat::drive::Event;

    const HELPERS: &str = r#"{"helpers":[{"id":"r1","session":"r1","terminal":"5","agent":"codex","name":"Codex","about":"Check the page","at":"asks","says":"Which colour?","ask":"r1"},{"id":"r2","session":"r2","terminal":"6","agent":"claude","name":"Survey","about":"Look","at":"works"}]}"#;

    #[test]
    fn what_an_agent_begun_here_asked_is_of_this_conversation_once_it_was_answered() {
        let mut t = talk("helpers-ask");
        let mut driver = Taker::default();
        t.request(&person(), &request(r#"{"key":"m","do":"send","text":"Ask them"}"#), &mut driver);
        t.apply(Event::State(request(HELPERS)), &mut driver);
        let state = t.state();
        assert_eq!(state.arr("helpers").len(), 2);
        // It is asked beside the conversation: that goes on meanwhile, and its
        // own agent asks nothing.
        assert!(state.arr("asks").is_empty() && state.str("phase") != Some("asking"));
        assert!(t.recent(9).iter().all(|item| item.str("kind") != Some("ask")));

        assert!(t.helper_that_asks("r2").is_none() && t.helper_that_asks("").is_none());
        let helper = t.helper_that_asks("r1").unwrap();
        t.helper_answered(&helper, "Ada's iPhone", "k1", Some("Blue"));
        let card = t.recent(9).pop().unwrap();
        let said = |name: &str| card.str(name).unwrap_or_default().to_owned();
        assert_eq!([said("kind"), said("of"), said("title"), said("state")], ["ask", "choose", "Codex asks: Which colour?", "answered"]);
        assert_eq!(card.get("answer").unwrap().text(), r#"{"by":"Ada's iPhone","answers":{"q1":["Blue"]},"key":"k1"}"#);
        assert_eq!(card.get("from").unwrap().text(), r#"{"ask":"r1","agent":"codex","name":"Codex","session":"r1","terminal":"5"}"#);
        // It goes on, by what is known here, until the Core says how it stands.
        let state = t.state();
        let one = &state.arr("helpers")[0];
        assert_eq!((one.str("at"), one.str("says"), one.str("ask"), one.str("about")), (Some("works"), None, None, Some("Check the page")));

        // The same request again is no second answer, and another's is told
        // whose came first.
        let again = |t: &mut Talk, key: &str| t.request(&person(), &request(&format!(r#"{{"key":"{key}","do":"answer","ask":"r1","answers":{{"q1":["Red"]}}}}"#)), &mut Taker::default());
        assert_eq!(again(&mut t, "k1"), r#"{"re":"k1","ok":true}"#);
        assert!(again(&mut t, "k2").contains("Ada's iPhone answered it already."));
        assert_eq!(t.recent(9).iter().filter(|item| item.str("kind") == Some("ask")).count(), 1);
    }

    #[test]
    fn what_was_passed_over_leaves_no_trace() {
        let mut t = talk("helpers-pass");
        t.apply(Event::State(request(HELPERS)), &mut Taker::default());
        let helper = t.helper_that_asks("r1").unwrap();
        t.helper_answered(&helper, "", "k1", None);
        assert!(t.recent(9).is_empty());
        assert_eq!(t.state().arr("helpers")[0].str("at"), Some("stopped"));
        // One that is no more is not answered by its receipt.
        t.apply(Event::State(request(r#"{"helpers":null}"#)), &mut Taker::default());
        assert!(t.helper_that_asks("r1").is_none() && t.state().get("helpers").is_none());
    }
}

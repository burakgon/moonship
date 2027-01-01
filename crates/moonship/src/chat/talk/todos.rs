//! The list an agent keeps of what it does, as it stands over the field of a
//! chat (0.49). Which list that is, and until when, is decided here once, so
//! that every window and phone shows the same.

use super::{J, Talk};

/// The newest list the agent wrote.
#[derive(Debug)]
pub(super) struct List {
    /// As the state tells it.
    told: J,
    /// Something of it is not done.
    left: bool,
    /// Another turn began since.
    past: bool,
}

impl List {
    /// None where there is nothing on it.
    fn of(plan: &J, past: bool) -> Option<List> {
        let steps = plan.arr("steps");
        let is = |state: &'static str| move |step: &J| step.str("state") == Some(state);
        let at = steps.iter().position(is("doing")).or_else(|| steps.iter().position(|step| !is("done")(step)));
        let done = steps.iter().filter(|step| is("done")(step)).count();
        let mut told = J::obj().with("item", plan.str("id")?).with("done", done).with("of", steps.len());
        if let Some(at) = at {
            let step = &steps[at];
            let words = step.str("does").filter(|_| is("doing")(step)).or_else(|| step.str("text")).unwrap_or_default();
            told = told.with("at", at).with("text", words);
        }
        (!steps.is_empty()).then_some(List { told, left: at.is_some(), past })
    }
}

impl Talk {
    /// The list that stands. It stays past its turn until another begins;
    /// and past that, too, where something of it is left and the agent keeps
    /// one list through the conversation, as Claude does: the others make one
    /// for each turn.
    pub(super) fn todos(&self) -> Option<&J> {
        let keeps = self.head.str("agent") == Some("claude");
        self.list.as_ref().filter(|list| !list.past || list.left && keeps).map(|list| &list.told)
    }

    /// An item as it is put, `new` or anew.
    pub(super) fn note_list(&mut self, item: &J, new: bool) {
        match item.str("kind") {
            Some("plan") => self.find_list(),
            Some("turn") if new => {
                if let Some(list) = &mut self.list {
                    list.past = true;
                }
            }
            _ => {}
        }
    }

    /// Looks for the newest list anew.
    pub(super) fn find_list(&mut self) {
        let mut past = false;
        let newest = self.entries.iter().rev().find(|entry| {
            past |= entry.kind == "turn";
            entry.kind == "plan"
        });
        self.list = newest.and_then(|entry| self.item(&entry.id)).and_then(|plan| List::of(&plan, past));
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{request, talk};
    use super::*;

    fn told(talk: &Talk) -> String {
        talk.state().get("todos").map(J::text).unwrap_or_default()
    }

    #[test]
    fn the_list_of_what_an_agent_does_stands_until_it_is_over() {
        for claude in [true, false] {
            let mut t = talk(if claude { "todos-claude" } else { "todos-codex" });
            t.head = J::obj().with("agent", if claude { "claude" } else { "codex" });
            t.put(request(r#"{"id":"t1","kind":"turn","began":1000}"#));
            assert_eq!(told(&t), "");
            let plan = |turn: &str, steps: [&str; 3]| {
                let steps: Vec<String> = steps.iter().zip(["Look", "Mend", "Test"]).map(|(state, text)| format!(r#"{{"text":"{text}","state":"{state}","does":"{text}ing"}}"#)).collect();
                request(&format!(r#"{{"id":"plan-{turn}","kind":"plan","turn":"{turn}","steps":[{}]}}"#, steps.join(",")))
            };
            t.put(plan("t1", ["done", "next", "doing"]));
            assert_eq!(told(&t), r#"{"item":"plan-t1","done":1,"of":3,"at":2,"text":"Testing"}"#);
            t.put(plan("t1", ["done", "next", "next"]));
            assert_eq!(told(&t), r#"{"item":"plan-t1","done":1,"of":3,"at":1,"text":"Mend"}"#);
            // It is there between two turns; a client that comes now has its
            // steps, too, however far back they are.
            t.put(request(r#"{"id":"t1","kind":"turn","began":1000,"end":"done","ms":9}"#));
            assert!(told(&t).contains("Mend"));
            t.put(request(r#"{"id":"t2","kind":"turn","began":2000}"#));
            for n in 0..9 {
                t.put(request(&format!(r#"{{"id":"x{n}","kind":"text","turn":"t2","text":"Hm."}}"#)));
            }
            assert_eq!(told(&t).contains("Mend"), claude);
            assert_eq!(t.hello(None, 2, false, false).iter().any(|line| line.contains(r#""kind":"plan""#)), claude);
            // All done, it is seen to be, and goes with the next turn.
            t.put(plan("t2", ["done", "done", "done"]));
            assert_eq!(told(&t), r#"{"item":"plan-t2","done":3,"of":3}"#);
            t.put(request(r#"{"id":"t2","kind":"turn","began":2000,"end":"done","ms":9}"#));
            assert!(!told(&t).is_empty());
            t.put(request(r#"{"id":"t3","kind":"turn","began":3000}"#));
            assert_eq!(told(&t), "");
            // Gone back to before that, the one of then stands again.
            t.take_out_of_it(&["t2".to_owned(), "t3".to_owned()], false);
            assert!(told(&t).contains("Mend"));
            t.put(request(r#"{"id":"plan-t1","kind":"plan","turn":"t1","steps":[]}"#));
            assert_eq!(told(&t), "");
        }
    }
}

//! Another conversation with the same agent where the one before stands: what
//! was said stays in sight over a line, and the agent no longer has it in
//! mind.
//!
//! A client begins one with its first message (0.51), as `{"do":"send",…,
//! "anew":true}`: both are one request, for the message never to go on in the
//! conversation it was not written for. Nothing changes before it comes, so
//! whoever asked for the new conversation in their field can still think
//! better of it there. Where it does not come, nothing is sent and no line
//! stays: the words are the field's again.

use super::*;
use crate::chat::drive::open::Refusal;

/// What the line is of, for the clients: a new conversation begins under it,
/// or one that was there before goes on, as the person chose it in the
/// Terminal.
pub const NEW: &str = "new";
pub const OTHER: &str = "other";

/// What a program in a Terminal hears that would begin one.
pub const BY_A_PERSON: &str = "Moonship cannot tell a person from a program inside a Terminal, so nothing there can begin another conversation. Begin it in a window or on a phone.";

/// What the Terminal's own program was asked for with a message: the line, and
/// the message that waits for it.
#[derive(Debug)]
pub(super) struct Begins {
    line: String,
    message: String,
    key: String,
}

impl Talk {
    /// From which of its items on the conversation is the one that goes on:
    /// behind the last line that says another began.
    pub(super) fn begun(&self) -> usize {
        let line = |e: &Entry| e.kind == "note" && self.item(&e.id).is_some_and(|item| begins(&item));
        self.entries.iter().rposition(line).map_or(0, |at| at + 1)
    }

    /// Whether nothing was said yet in the one that goes on: it is as new as
    /// one can be.
    pub fn says_nothing(&self) -> bool {
        !self.entries[self.begun()..].iter().any(|e| matches!(e.kind.as_str(), "user" | "turn" | "text" | "step"))
    }

    /// The first thing a person said in it, as a name.
    pub(super) fn first_said(&self) -> Option<String> {
        self.entries[self.begun()..].iter().filter(|e| e.kind == "user").find_map(|e| crate::conversations::titled(self.item(&e.id)?.str("text")?))
    }

    /// The line of another conversation, before it stands: what was gone back
    /// from goes on no more, and the name was the one's before.
    pub(super) fn begins_at(&mut self, line: &mut J) {
        self.settle_back();
        if line.get("of").is_none() {
            line.set("of", NEW);
        }
        if line.str("id").is_none_or(|id| !self.ids.contains_key(id)) {
            self.goes_by_none();
            self.secrets_end();
            self.pages_end();
            self.sign_in_over();
        }
    }

    /// Whether the message of `request` may begin another conversation, asked
    /// before anything changes for it.
    pub fn may_begin(&mut self, who: &Who, request: &J) -> Result<(), Refusal> {
        if who.inside {
            return Err(BY_A_PERSON.into());
        }
        self.said_in(who, request)?;
        if self.in_terminal() {
            return Err("It goes on in the Terminal now: bring the chat back first.".into());
        }
        // What waits was written for the one before, and would come into the
        // new one.
        match self.queue().len() {
            0 => {}
            1 => return Err("A message still waits for the conversation above: send it or take it out first.".into()),
            n => return Err(format!("{n} messages still wait for the conversation above: send them or take them out first.").into()),
        }
        if self.leaves() {
            return Err(super::moved::ON_ITS_WAY.into());
        }
        if let Some(was) = self.written_for(request) {
            return Err(format!("It works in {} now, and this was written for {was}.", self.folder()).into());
        }
        self.at_rest()
    }

    /// The message of `request` begins another conversation of the chat's own
    /// program: its line, then the message under it.
    pub(super) fn send_anew(&mut self, who: &Who, key: &str, request: &J, driver: &mut dyn Driver) -> Result<J, String> {
        if !self.sends.contains_key(key) && !self.says_nothing() {
            self.may_begin(who, request).map_err(|refusal| refusal.why)?;
            driver.control("clear", request)?;
            for event in driver.events() {
                self.apply(event, driver);
            }
        }
        let sent = self.send(who, key, &at_once(request), driver)?;
        self.draft_goes_on();
        Ok(sent)
    }

    /// The same in a Terminal, whose own program is asked for it next and
    /// takes a moment (`changes`): the line and the message stand in the chat
    /// at once.
    pub fn anew_waits(&mut self, who: &Who, key: &str, request: &J, driver: &mut dyn Driver) -> Result<(), String> {
        let line = format!("anew-{}", self.new_id());
        let text = anew(self.head.str("name").unwrap_or("The agent"));
        self.put(J::obj().with("id", line.as_str()).with("kind", "note").with("turn", J::Null).with("tone", "plain").with("of", NEW).with("text", text));
        match self.send(who, key, &at_once(request), driver) {
            Ok(sent) => {
                self.asked_anew = Some(Begins { line, message: sent.str("id").unwrap_or_default().to_owned(), key: key.to_owned() });
                Ok(())
            }
            Err(why) => {
                self.remove(&[line]);
                Err(why)
            }
        }
    }

    /// The one it was asked for with a message came: that message, and the
    /// place of the line it stands under.
    pub(super) fn anew_came(&mut self) -> Option<(String, f64)> {
        let begins = self.asked_anew.take()?;
        let at = self.entries.get(*self.ids.get(&begins.line)?)?.at;
        self.wrote = true;
        Some((begins.message, at))
    }

    /// It did not come. The line goes, and the message with it where whoever
    /// sent it hears so: it is in their field again. Else it stays, as not
    /// sent (`changed`).
    pub fn anew_stays(&mut self, heard: bool) {
        let Some(begins) = self.asked_anew.take() else { return };
        self.remove(&[begins.line]);
        if heard && self.gated.as_ref().and_then(|item| item.str("id")) == Some(&begins.message) {
            self.gated = None;
            self.untyped.retain(|id| *id != begins.message);
            self.sends.remove(&begins.key);
            self.remove(&[begins.message]);
        }
    }

    /// Another one began: what stands in the field goes to it, and waits for
    /// none any more.
    pub(super) fn draft_goes_on(&mut self) {
        let Some(mut draft) = self.draft.clone().filter(|draft| draft.flag("anew")) else { return };
        draft.remove("anew");
        if self.keep_draft(&draft).is_ok() {
            self.draft = Some(draft.clone());
            self.line(J::obj().with("draft", draft));
        }
    }
}

/// `request` as one that waits for nothing: the first message of a
/// conversation has none before it.
fn at_once(request: &J) -> J {
    request.clone().with("when", "now")
}

#[cfg(test)]
mod tests;

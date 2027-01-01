//! Another agent goes on in the same chat (0.54): what was said stays above a
//! line, and goes along with the first message to it. The one before keeps its
//! own conversation, and all that the head said of it is kept beside, for as
//! it comes back: it takes that up again then, and is told what was said while
//! it was away. Until a message goes, the change can be undone.

use super::*;
use crate::chat::brief::{self, Of};
use crate::chat::drive::back::Fork;
use crate::chat::failed::{Failed, Kind};
use crate::profiles::Away;

/// Of the head: what it said of each agent that went on here before, by the
/// profile it was had through.
const KEPT: &str = "agents";
/// Beside that, and in the head of the one there now: up to which place it
/// heard what was said here.
const HEARD: &str = "heard";
/// Of the head: the profile of the agent there now, where another was before.
const AS: &str = "as";
/// The profile its agent is had through, where that is not the agent's own.
const THROUGH: &str = "through";
/// What the note is of.
const AGENT: &str = "agent";
pub const UNDO: &str = "undo-agent";
/// The note that nothing goes through the profile of the agent here now.
pub(super) const NO_PROFILE: &str = "no-profile";

/// The members of a head that are its agent's.
const OWN: [&str; 24] = [
    "agent", "name", "session", "begun", "fork", "before", "model", "effort", "mode", "access", "thinking", "fast", "ultracode", "left", "placed", "file", "owed", "through", "usedUp", "goOn", "works",
    "closed", HEARD, AS,
];

/// Whom it goes on with: the agent as a chat, what it is called, the profile
/// it is had through, and what of model, effort and mode is chosen for it.
#[derive(Debug, Clone, Default)]
pub struct Next {
    pub agent: String,
    pub name: String,
    pub profile: String,
    pub chosen: J,
}

fn one(agent: &str, name: &str) -> J {
    J::obj().with("agent", agent).with("name", name)
}

/// Whether another agent goes on under `item`.
pub fn switched(item: &J) -> bool {
    item.str("kind") == Some("note") && item.str("of") == Some(AGENT)
}

/// What a chat begins with that goes on from a conversation in a Terminal, in
/// its place: `head` is what is known of that one, and `heard` where it ends.
pub fn took_over(head: &mut J, was: &J, profile: &str, heard: f64) {
    let kept = OWN.iter().filter(|key| !matches!(**key, "fork" | "before" | CARRY)).fold(J::obj(), |kept, key| match was.get(key) {
        Some(value) if *value != J::Null => kept.with(key, value.clone()),
        _ => kept,
    });
    let kept = kept.with("begun", "yes").with(HEARD, heard);
    head.set(KEPT, J::obj().with(profile, kept));
}

/// The line under which the next agent goes on.
pub fn line(id: &str, from: &J, to: &J) -> J {
    let text = format!("{} goes on from here.", to.str("name").unwrap_or("Another agent"));
    let undo = J::obj().with("id", UNDO).with("name", "Undo");
    J::obj().with("id", id).with("kind", "note").with("turn", J::Null).with("tone", "plain").with("of", AGENT).with("from", from.clone()).with("to", to.clone()).with("text", text).with("action", undo)
}

impl Talk {
    /// Whether another agent can go on here: it is a conversation of the
    /// person's own, and no side question.
    pub(super) fn can_switch(&self) -> bool {
        let side = self.head.get("from").and_then(|from| from.str("as")) == Some("side");
        !self.helper && !side && !self.head.flag("play") && self.begins().is_none() && self.told.get("setup").is_none()
    }

    /// The last line under which an agent goes on, where nothing was said to
    /// it yet.
    fn unsaid_line(&self) -> Option<J> {
        let at = self.entries.iter().rposition(|e| e.kind == "note" && self.item(&e.id).is_some_and(|item| switched(&item)))?;
        (!self.said_since(self.entries[at].at)).then(|| self.item(&self.entries[at].id)).flatten()
    }

    /// Whether the person said anything here behind place `at` that went.
    fn said_since(&self, at: f64) -> bool {
        self.entries.iter().rev().take_while(|e| e.at > at).any(|e| e.kind == "turn" || e.kind == "user" && self.item(&e.id).is_some_and(|item| super::back::sent(&item)))
    }

    /// The line whose change can still be undone is `id`: whom it went on from.
    pub fn undoes_agent(&self, id: &str) -> Option<String> {
        self.unsaid_line().filter(|line| line.str("id") == Some(id))?.get("from")?.str("profile").map(str::to_owned)
    }

    /// The agents that have a conversation of their own here, for the state.
    pub(super) fn tell_had(&self, state: &mut J) {
        let kept = self.head.get(KEPT).map_or(&[][..], J::members);
        let had: Vec<J> = kept.iter().filter(|(_, kept)| matches!(kept, J::Obj(_))).map(|(profile, kept)| one(profile, kept.str("name").unwrap_or_default())).collect();
        if !had.is_empty() {
            state.set("had", J::Arr(had));
        }
    }

    /// `next` goes on from here in place of the agent that is had through
    /// `own`: what the head says from now on, and the line. Everything of it is
    /// on the disk as one, for the program that goes on with it.
    pub fn goes_on_with(&mut self, next: &Next, own: &str) {
        self.settle_back();
        let word = |head: &J, key: &str| head.str(key).unwrap_or_default().to_owned();
        let last = self.entries.last().map_or(0.0, |entry| entry.at);
        // What still waits to be told with its first message it has not heard.
        let owed = !word(&self.head, CARRY).is_empty();
        let heard = if owed { self.head.num(HEARD).unwrap_or(0.0) } else { last };
        let mut kept = self.head.get(KEPT).filter(|kept| matches!(kept, J::Obj(_))).cloned().unwrap_or_else(J::obj);
        let was = OWN.iter().fold(J::obj(), |was, key| match self.head.get(key) {
            Some(value) if *value != J::Null => was.with(key, value.clone()),
            _ => was,
        });
        // One that never had a conversation is had again as a new one.
        let had = !word(&was, "session").is_empty() || Fork::of(was.get("fork")).is_some();
        kept.set(own, if had { was.with(HEARD, heard) } else { J::Null });
        let before = kept.get(&next.profile).filter(|before| matches!(before, J::Obj(_))).cloned();
        kept.remove(&next.profile);
        let mut change = OWN.iter().fold(J::obj(), |change, key| change.with(key, before.as_ref().and_then(|before| before.get(key)).cloned().unwrap_or(J::Null)));
        let knows = before.as_ref().map_or(0.0, |before| before.num(HEARD).unwrap_or(0.0));
        let items: Vec<J> = self.entries.iter().filter(|e| e.at > knows).filter_map(|e| self.item(&e.id)).collect();
        let from = one(&word(&self.head, "agent"), &word(&self.head, "name")).with("profile", own);
        let (agent, name, session) = (word(&self.head, "agent"), word(&self.head, "name"), word(&self.head, "session"));
        // Whoever said something in it since: one agent, or several.
        let other = |line: &J, key: &str| line.get(key).and_then(|who| who.str("name")) != Some(&name);
        let others = items.iter().filter(|item| switched(item)).any(|line| other(line, "to") || knows == 0.0 && other(line, "from"));
        let of = Of { name: if others { "the agent" } else { &name }, folder: self.folder(), agent: &agent, session: &session };
        let carry = self.said_since(knows).then(|| if knows > 0.0 { brief::meanwhile(&of, &items) } else { brief::brief(&of, &items) });
        for (key, value) in next.chosen.members() {
            change.set(key, value.clone());
        }
        let change = change
            .with("agent", next.agent.as_str())
            .with("name", next.name.as_str())
            .with(AS, next.profile.as_str())
            .with(THROUGH, next.profile.as_str())
            .with(HEARD, knows)
            .with(CARRY, carry.map_or(J::Null, J::Str))
            .with(KEPT, kept);
        let line_of_now = self.unsaid_line();
        let first = !self.said_since(0.0);
        self.change_head(&change);
        // Changed again with nothing said between: one line, or none where it
        // is the one before.
        let from = line_of_now.as_ref().and_then(|line| line.get("from")).cloned().unwrap_or(from);
        if let Some(id) = line_of_now.as_ref().and_then(|line| line.str("id")) {
            self.remove(&[id.to_owned()]);
        }
        if !first && from.str("profile") != Some(&next.profile) {
            let id = format!("agent-{}", self.new_id());
            self.put(line(&id, &from, &one(&next.agent, &next.name).with("profile", next.profile.as_str())));
        }
    }

    /// Something goes to the agent: it stays the one that goes on.
    pub(super) fn settle_agent(&mut self) {
        if self.head.get(KEPT).is_none() {
            return;
        }
        // What went stands behind the line by now: it counts once it is kept.
        let last = self.entries.iter().rev().filter(|entry| entry.kind == "note").filter_map(|entry| self.item(&entry.id)).find(switched);
        if let Some(mut line) = last.filter(|line| line.get("action").is_some()) {
            line.remove("action");
            self.put(line);
        }
    }

    /// Its agent is had through `profile`: said to the chat that takes its
    /// place.
    pub fn is_had_through(&mut self, profile: &str) {
        self.set_head(AS, J::from(profile));
    }

    /// It says which profile that is, which a chat of before 0.62 does not.
    pub fn says_its_profile(&mut self) {
        let agent = self.head.str("agent").and_then(crate::chat::agent_of);
        let through = agent.map(|agent| crate::profiles::told(agent).profile).unwrap_or_default();
        if !through.is_empty() && self.head.get(AS).is_none() && self.head.get(THROUGH).is_none() {
            self.set_head(THROUGH, J::from(through));
        }
    }

    /// The profile its agent is had through is `away`, or there. Without it what
    /// was said is there to be read, and what a person writes waits: it goes to
    /// another account by their word alone.
    pub fn profile_is(&mut self, away: Option<Away>) {
        let text = away.as_ref().map(|away| format!("{} Nothing is sent until it is there again, or until you continue with another agent.", away.why));
        self.profile_away = away;
        let said = self.item(NO_PROFILE).map(|note| note.str("text").unwrap_or_default().to_owned());
        match text {
            Some(text) if said.as_ref() != Some(&text) => drop(self.put(Failed::new(Kind::Access, text).on(J::obj().with("id", NO_PROFILE)))),
            None if said.is_some() => self.remove(&[NO_PROFILE.to_owned()]),
            _ => {}
        }
    }

    pub fn profile_away(&self) -> Option<&Away> {
        self.profile_away.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Taker, Tried, person, request, talk};
    use super::*;

    fn say(t: &mut Tried, d: &mut Taker, text: &str) {
        t.request(&person(), &J::obj().with("key", text.replace(' ', "-")).with("do", "send").with("text", text), d);
        t.settle("done");
        t.next(d);
    }

    fn next(profile: &str, name: &str) -> Next {
        Next { agent: profile.into(), name: name.into(), profile: profile.into(), chosen: J::obj() }
    }

    fn lines(t: &Tried) -> Vec<String> {
        t.recent(usize::MAX).iter().filter(|item| switched(item)).map(|item| format!("{}{}", item.str("text").unwrap(), if item.get("action").is_some() { " (Undo)" } else { "" })).collect()
    }

    #[test]
    fn another_agent_goes_on_with_what_was_said_and_the_first_comes_back_to_its_own() {
        let mut t = talk("switched");
        let mut d = Taker::default();
        for (key, value) in [("agent", "claude"), ("name", "Claude Code"), ("session", "s-claude"), ("begun", "yes"), ("model", "opus"), ("title", "Orbit")] {
            t.head.set(key, value);
        }
        say(&mut t, &mut d, "Draw the orbit");
        let codex = Next { chosen: J::obj().with("model", "gpt-6"), ..next("codex", "Codex") };
        t.goes_on_with(&codex, "claude");
        let word = |t: &Tried, key: &str| t.head.str(key).unwrap_or_default().to_owned();
        assert_eq!((word(&t, "agent"), word(&t, "name"), word(&t, "model"), word(&t, "session"), word(&t, "title")), ("codex".into(), "Codex".into(), "gpt-6".into(), String::new(), "Orbit".into()));
        assert!(word(&t, CARRY).contains("Draw the orbit") && word(&t, CARRY).contains("Claude Code"));
        assert_eq!(lines(&t), ["Codex goes on from here. (Undo)"]);
        assert_eq!(t.state().arr("had")[0].text(), r#"{"agent":"claude","name":"Claude Code"}"#);
        let line = t.recent(1)[0].str("id").unwrap().to_owned();
        assert_eq!(t.undoes_agent(&line).as_deref(), Some("claude"));
        // Undone, all is as it was, and nothing is told twice.
        t.goes_on_with(&next("claude", "Claude Code"), "codex");
        assert_eq!((word(&t, "session"), word(&t, "begun"), word(&t, "model"), word(&t, CARRY)), ("s-claude".into(), "yes".into(), "opus".into(), String::new()));
        assert!(lines(&t).is_empty() && t.state().get("had").is_none());
        // Once something was said to the other, it stays; and the one before is
        // told that, and no more, as it comes back.
        t.goes_on_with(&codex, "claude");
        t.head.set("session", "s-codex");
        say(&mut t, &mut d, "Now in colour");
        t.set_head(CARRY, J::Null);
        assert_eq!(lines(&t), ["Codex goes on from here."]);
        t.goes_on_with(&next("claude", "Claude Code"), "codex");
        let carry = word(&t, CARRY);
        assert!(carry.contains("Now in colour") && !carry.contains("Draw the orbit") && carry.contains("went on in it with Codex since"), "{carry}");
        assert_eq!((word(&t, "session"), lines(&t).len()), ("s-claude".into(), 2));
        // Away again before it heard that, it still has to.
        t.goes_on_with(&next("codex", "Codex"), "claude");
        assert_eq!(word(&t, CARRY), "");
        t.goes_on_with(&next("claude", "Claude Code"), "codex");
        assert!(word(&t, CARRY).contains("Now in colour"));
        // A third hears of both, and by no one's name.
        say(&mut t, &mut d, "And a moon");
        t.set_head(CARRY, J::Null);
        t.goes_on_with(&next("pi", "Pi"), "claude");
        let carry = word(&t, CARRY);
        assert!(carry.contains("Draw the orbit") && carry.contains("And a moon") && carry.contains("the person had with the agent"), "{carry}");
    }

    /// What was said is there to be read, the note says which profile is gone,
    /// and nothing that waits goes, by itself or with a press.
    #[test]
    fn nothing_goes_while_the_profile_of_the_agent_is_away() {
        let mut t = talk("profile-away");
        let mut d = Taker::default();
        t.head.set("agent", "claude");
        say(&mut t, &mut d, "first");
        let note = |t: &Tried| t.item(NO_PROFILE).map(|note| format!("{} [{}]", note.str("text").unwrap(), note.get("action").and_then(|action| action.str("id")).unwrap_or_default()));
        let away = Away { id: "claude@work".into(), why: "Its profile claude@work was removed.".into() };
        t.profile_is(Some(away.clone()));
        t.profile_is(Some(away.clone()));
        assert_eq!(note(&t).as_deref(), Some("Its profile claude@work was removed. Nothing is sent until it is there again, or until you continue with another agent. [other-account]"));
        let asks = |t: &mut Tried, d: &mut Taker, line: &str| request(&t.request(&person(), &request(line), d));
        let sent = asks(&mut t, &mut d, r#"{"key":"a","do":"send","when":"now","text":"second"}"#);
        assert!(sent.flag("ok"), "{sent:?}");
        t.rouse(&mut d);
        asks(&mut t, &mut d, r#"{"key":"b","do":"go"}"#);
        let now = J::obj().with("key", "c").with("do", "now").with("id", sent.str("id").unwrap());
        assert_eq!(asks(&mut t, &mut d, &now.text()).str("error"), Some("Its profile claude@work was removed."));
        t.next(&mut d);
        assert_eq!((d.sent.len(), d.woken, t.queue().len()), (1, 0, 1));
        const WAIT: Option<&str> = Some("They wait until its profile claude@work is there again.");
        assert_eq!(t.state().str("held"), WAIT);
        // The next program says so too, with the way out of it, and a restart is
        // not what they wait for.
        let (said, mut t) = (note(&t), t.again());
        assert_eq!(note(&t), said);
        t.profile_is(Some(away));
        assert_eq!((note(&t), t.state().str("held")), (said, WAIT));
        t.profile_is(None);
        asks(&mut t, &mut d, r#"{"key":"d","do":"go"}"#);
        t.next(&mut d);
        assert_eq!((note(&t), d.sent.len()), (None, 2));
    }

    #[test]
    fn in_a_chat_in_which_nothing_was_said_no_line_stands() {
        let mut t = talk("switched-empty");
        t.head.set("agent", "claude");
        t.head.set("session", "s1");
        t.goes_on_with(&next("codex", "Codex"), "claude");
        assert!(lines(&t).is_empty() && t.head.str(CARRY).is_none());
    }
}

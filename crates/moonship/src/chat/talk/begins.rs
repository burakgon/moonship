//! What the chats of a profile begin with (0.54): told with the choice of what
//! this one's agent may do unasked, and changed from there, on the computer the
//! agent runs on. So a person sets it where they see it, in any chat, from a
//! window or a phone.

use super::Talk;
use crate::agents::Agent;
use crate::chat::js::J;
use crate::profiles::{self, access};

impl Talk {
    /// Its agent, and the profile it is had through, where a start of that can
    /// say what it may do.
    fn begun_through(&self) -> Option<(Agent, String)> {
        let agent = crate::chat::agent_of(self.head.str("agent")?).filter(|agent| !access::offered(*agent).is_empty())?;
        if self.helper || self.head.flag("play") {
            return None;
        }
        // In a test the profile of whoever runs it is none of its business.
        let through = if cfg!(test) { String::new() } else { profiles::told(agent).profile };
        Some((agent, if through.is_empty() { agent.name().to_owned() } else { through }))
    }

    /// Tells what the chats of its profile begin with beside its modes: the
    /// word of that, empty where the profile says none, and how that is called.
    pub(super) fn tells_begins(&mut self) {
        let Some((agent, id)) = self.begun_through() else { return };
        let all = if cfg!(test) { profiles::Profiles::default() } else { profiles::read() };
        let Some(profile) = all.known(&id) else { return };
        let begins = J::obj().with("access", access::begun_with(agent, &profile.arguments).unwrap_or_default()).with("of", crate::chat::carry::called(&profile));
        let told = |option: &J| if option.str("id") == Some("mode") { option.clone().with("begins", begins.clone()) } else { option.clone() };
        let options = self.told.arr("options").iter().map(told).collect();
        self.told.set("options", J::Arr(options));
    }

    /// The chats and Terminals of its profile begin with the `access` that
    /// `request` names from now on, or with the agent's own where it is empty.
    /// This one stays as it is.
    pub(super) fn begin_with(&mut self, request: &J) -> Result<J, String> {
        let (_, id) = self.begun_through().ok_or("This agent is not told by its profile what it may do.")?;
        profiles::set(&id, "access", request.str("access").unwrap_or_default())?;
        self.tells_begins();
        Ok(J::obj())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Taker, talk};
    use super::*;
    use crate::chat::drive::Event;

    #[test]
    fn a_chat_tells_what_the_chats_of_its_profile_begin_with_beside_its_modes() {
        let (mut chat, mut driver) = (talk("begins"), Taker::default());
        chat.head.set("agent", "claude");
        let options = r#"[{"id":"model","value":"opus"},{"id":"mode","value":"plan","choices":[{"id":"plan","plan":true}]}]"#;
        chat.apply(Event::State(J::obj().with("options", J::parse(options).unwrap())), &mut driver);
        let told = chat.told.arr("options");
        assert_eq!(told[0].get("begins"), None);
        assert_eq!(told[1].get("begins").unwrap().text(), r#"{"access":"","of":"Claude Code"}"#);
        // Pi asks nothing, and a Helper is not begun by a person's choice.
        for (agent, helper) in [("pi", false), ("claude", true)] {
            chat.head.set("agent", agent);
            chat.helper = helper;
            chat.apply(Event::State(J::obj().with("options", J::parse(options).unwrap())), &mut driver);
            assert_eq!(chat.told.arr("options")[1].get("begins"), None, "{agent}");
            assert!(chat.begin_with(&J::obj().with("access", "full")).is_err());
        }
    }
}

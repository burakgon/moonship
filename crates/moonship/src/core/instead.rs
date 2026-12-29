//! Another agent goes on with a conversation (0.54): what its chat's program,
//! or the one that reads it in its Terminal, asks this Core for that.
use super::*;

impl Core {
    /// `agent-now TERMINAL PROFILE`: the chat there goes on through that
    /// profile, or none. `agent-there TERMINAL FOLDER WORDS…`: a chat opened
    /// where Terminal is, whose number is the answer. `agent-over TERMINAL
    /// NEW`: Terminal closes, and `NEW` is what it was in the list.
    pub(super) fn agent_request(&mut self, client: RawFd, args: &[&str]) -> Result<Reply, String> {
        let [word, id, rest @ ..] = args else { return Err(crate::projects::UNKNOWN.into()) };
        let id = id.parse::<u32>().ok().filter(|id| self.live(*id)).ok_or_else(|| format!("There is no Terminal {id}."))?;
        // The chat that did not come is closed by the one that opened it.
        let whose = self.who_asks(client).terminal();
        if whose.is_some_and(|whose| whose != id && self.instead.get(&id) != Some(&whose)) {
            return Err("That Terminal is not yours.".into());
        }
        let text = |text: String| Reply::Text { text };
        match (*word, rest) {
            ("agent-now", [profile]) if profile.is_empty() || crate::profiles::named(profile).is_some() => {
                self.layout.set_profile(id, (*profile).to_owned(), String::new());
                self.layout_changed = true;
                self.keep_layout_now();
                Ok(text(String::new()))
            }
            ("agent-there", [folder, words @ ..]) if words.first().is_some_and(|word| word.starts_with("chat:")) => {
                match self.terminals.get(&id).and_then(|t| agent(id, t, &self.layout)).map(|agent| agent.status).unwrap_or_default().as_str() {
                    "working" => return Err("It works now. Stop it first.".into()),
                    "blocked" => return Err("Answer what it asks first.".into()),
                    _ => {}
                }
                let words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
                let workspace = self.layout.workspaces.get(&id).cloned();
                let place = self.layout.place(id);
                let new = self.open_in(&words, folder, &[], None, workspace.as_deref(), None).map_err(|error| error.to_string())?;
                let _ = self.layout.tab(new, place);
                self.instead.insert(new, id);
                self.keep_layout_now();
                Ok(text(new.to_string()))
            }
            ("agent-over", [new]) => {
                if let Ok(new) = new.parse::<u32>() {
                    if !self.live(new) {
                        return Err("The chat is not there any more. Nothing was changed.".into());
                    }
                    self.instead.remove(&new);
                    self.list_goes_on(id, new);
                } else {
                    self.instead.remove(&id);
                }
                self.close(id);
                self.keep_layout_now();
                Ok(text(String::new()))
            }
            _ => Err(crate::projects::UNKNOWN.into()),
        }
    }
}

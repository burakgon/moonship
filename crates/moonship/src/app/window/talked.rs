//! A conversation named in the words of a message, pressed: where it is open
//! it comes to the front, on whatever computer that is, and one that is closed
//! is offered to go on, as Search does it.
use super::navigation::Standing;
use super::*;
use crate::app::conversations::{Conversation, Conversations};
use crate::app::talk::pills::Talked;

/// One that is looked for among those its computer keeps: where the person
/// was as they pressed, and where the words for it stand.
pub(super) struct Sought {
    talked: Talked,
    told: Conversations,
    from: (Connection, Standing),
    under: Rect,
}

/// The one of `rows` that `talked` is: by its whole name, or by the letters
/// that name begins with where they are no other's. Of two accounts that each
/// have one by that name it is the one that is open.
fn found(rows: Vec<Conversation>, talked: &Talked) -> Option<Conversation> {
    let mut like: Vec<Conversation> = rows.into_iter().filter(|row| row.agent == talked.agent && row.id.starts_with(&talked.session)).collect();
    if like.iter().any(|row| row.id == talked.session) {
        like.retain(|row| row.id == talked.session);
    }
    let one = like.windows(2).all(|two| two[0].id == two[1].id);
    let open = like.iter().position(|row| row.terminal.is_some()).unwrap_or(0);
    (one && !like.is_empty()).then(|| like.swap_remove(open))
}

impl Viewer {
    /// Opens the conversation that `talked` names, whose words stand at
    /// `under`.
    pub(super) fn open_talked(&mut self, view: View, talked: Talked, under: Rect) {
        let route = match &talked.on {
            None => Some(self.connection.clone()),
            Some(computer) => self.route_of(computer),
        };
        let Some(route) = route else {
            return self.toast_failed(view, format!("{} is none of your computers.", talked.on.unwrap_or_default()));
        };
        // One that goes on in its Terminal is known by its session here.
        let open = self.bar_at(&route).and_then(|bar| bar.ids().iter().copied().find(|&id| bar.talk_of(id) == Some(talked.session.as_str())));
        if let Some(id) = open {
            return self.visit_terminal(view, &route, id);
        }
        let able = self.bar_at(&route).is_none_or(|bar| !bar.projects.ready || bar.projects.conversations);
        let waker = view.waker();
        let told = Conversations::new(route, able, move || waker.wake());
        self.sought = Some(Sought { talked, told, from: (self.connection.clone(), self.standing()), under });
        self.tend_talked(view);
    }

    /// Goes there once its computer told of it, unless the person went
    /// elsewhere meanwhile.
    pub(super) fn tend_talked(&mut self, view: View) {
        if self.sought.as_mut().is_none_or(|sought| sought.told.waits() && !sought.told.poll()) {
            return;
        }
        let Some(Sought { talked, told, from: (route, standing), under }) = self.sought.take() else { return };
        if !self.connection.same(&route) || !self.stands_still(view, standing) {
            return;
        }
        view.request_frame();
        if let Some(reason) = told.error {
            return self.toast_failed(view, reason);
        }
        match found(told.rows, &talked) {
            None => self.toast_failed(view, format!("“{}” is no longer among the conversations{}.", talked.name, talked.on.map_or(String::new(), |on| format!(" on {on}")))),
            Some(conversation) => match conversation.terminal {
                Some(id) => self.visit_terminal(view, &told.route, id),
                None => self.resume_menu(view, told.route, conversation, under),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A few letters are enough where they are of one alone, and never of
    /// another agent's.
    #[test]
    fn a_conversation_is_found_by_its_name_or_by_the_letters_it_begins_with() {
        let row = |agent: &str, id: &str| Conversation { agent: agent.into(), id: id.into(), title: id.into(), folder: String::new(), used: 0, chat: true, running: false, terminal: None, profile: String::new(), listed: true, journal: false, branch: String::new(), went: None };
        let rows = || vec![row("claude", "3f2a9c1e-7a10"), row("claude", "3f2a9c1e"), row("claude", "3f2b"), row("codex", "77")];
        let find = |agent: &str, session: &str| found(rows(), &Talked { name: "Mend".into(), on: None, agent: agent.into(), session: session.into() }).map(|row| row.id);
        assert_eq!(find("claude", "3f2a9c1e").as_deref(), Some("3f2a9c1e"));
        assert_eq!(find("claude", "3f2a9c1e-").as_deref(), Some("3f2a9c1e-7a10"));
        assert_eq!(find("claude", "3f2").as_deref(), None);
        assert_eq!(find("claude", "77"), None);
        assert_eq!(find("codex", "7").as_deref(), Some("77"));
        // Two accounts have one by that name: the one that is open is meant,
        // and of two that are closed the first.
        let of = |profile: &str, terminal: Option<u32>| Conversation { profile: profile.into(), terminal, ..row("pi", "9c4d") };
        let whose = |rows: Vec<Conversation>, session: &str| found(rows, &Talked { name: "Mend".into(), on: None, agent: "pi".into(), session: session.into() }).map(|row| row.profile);
        assert_eq!(whose(vec![of("pi@home", None), of("pi@work", Some(7))], "9c4d").as_deref(), Some("pi@work"));
        assert_eq!(whose(vec![of("pi@home", None), of("pi@work", None)], "9c").as_deref(), Some("pi@home"));
    }
}

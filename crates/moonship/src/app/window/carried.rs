//! All of a chat goes on under another account of its agent (0.52), as the
//! window has it: the accounts in the chat's "…", each with what its plan has
//! left; the question before the copy is made, which says what it costs and
//! what stays; the way to it once it is there, from where it was asked and
//! later from the one it left; and the question before something is sent in
//! that one after all.
//!
//! The chat's program makes the copy and has its computer open it
//! (`chat/host/carrying.rs`). A new chat that is told what was said stays the
//! other way, and the one for another agent.
use super::confirm::Matter;
use super::menu::{Menu, Offer};
use super::navigation::Standing;
use super::*;
use crate::app::new_tab::{self, Profile, Told};
use crate::app::question::{Question, Tone, Words};
use crate::app::talk::carried::{ACCOUNT, Ask};
use crate::app::page;
use crate::usage::Problem;

/// How long the way to a copy is kept: one that opens later is in the list,
/// and the person went on meanwhile.
const LED: Duration = Duration::from_secs(20);
/// The most of the name of what runs in the background that is said.
const NAMED: usize = 40;

/// A copy asked for: of the chat of `terminal`, what it goes on as, and where
/// the person was as they asked. Only there it comes in front.
pub(super) struct Asked {
    route: Connection,
    terminal: u32,
    name: String,
    from: Standing,
    since: Instant,
}

/// What a plan has left, as a row says it and as a sentence does; nothing
/// where its computer did not read it.
pub(super) struct Left {
    pub(super) row: String,
    said: String,
}

pub(super) fn left_of(route: &Connection, profile: &Profile) -> Option<Left> {
    let told = route.reading(&profile.id)?;
    let now = new_tab::now();
    if let Some(until) = new_tab::used_up(&told, now) {
        let said = until.map_or_else(|| "used up".to_owned(), |at| format!("used up until {}", crate::usage::when(at, now, new_tab::offset())));
        return Some(Left { row: "used up".into(), said });
    }
    match &told {
        Told::Problem(Problem::SignedOut) => Some(Left { row: "not signed in".into(), said: String::new() }),
        _ => new_tab::shown_window(&told).map(|window| Left { row: format!("{}% left", new_tab::left_of(window).0), said: new_tab::left_words(window, now, new_tab::offset()) }),
    }
}

/// Whose account it is and what that has left, in a sentence: nothing where
/// neither is known.
pub(super) fn whose(name: &str, account: Option<&str>, left: Option<&Left>) -> Option<String> {
    let said = left.map(|left| left.said.as_str());
    match (account, said) {
        (_, Some("")) => Some(format!("{name} is not signed in: its Terminal asks for that first.")),
        (Some(who), Some(said)) => Some(format!("{name} is signed in as {who}: {said}.")),
        (Some(who), None) => Some(format!("{name} is signed in as {who}.")),
        (None, Some(said)) => Some(format!("{name}: {said}.")),
        (None, None) => None,
    }
}

/// What the question says under its title.
fn costs(name: &str, stands: &crate::app::talk::carried::Stands, account: Option<&str>, left: Option<&Left>) -> Vec<(Tone, String)> {
    let mut lines = vec!["A copy of the whole conversation goes on in a tab of its own, with the same model, effort and permissions. This one stays as it is.".to_owned()];
    lines.extend(whose(name, account, left));
    let all = stands.tokens.map(|n| format!(": about {} tokens", crate::app::talk::tokens(n))).unwrap_or_default();
    lines.push(format!("It reads the whole conversation once more{all}. A new chat that starts with a summary reads less, and knows less."));
    if !stands.background.is_empty() {
        let names: Vec<String> = stands.background.iter().map(|name| super::takeback::short(name, NAMED)).collect();
        lines.push(format!("What runs in the background stays here: {}.", page::names(&names)));
    }
    lines.into_iter().map(|line| (Tone::Plain, line)).collect()
}

impl Viewer {
    /// The other accounts of the agent of the chat of `id`, as its computer
    /// lists them: without those that are left out of every choice.
    fn other_accounts(&self, id: u32) -> Vec<Profile> {
        let Some(bar) = &self.bar else { return Vec::new() };
        let own = bar.profile_of(id);
        let Some(agent) = own.map(|own| own.agent).or_else(|| bar.agent_in(id)) else { return Vec::new() };
        let others = self.listed_profiles(&self.connection).into_iter();
        others.filter(|to| to.agent == agent && !to.hidden && own.is_none_or(|own| own.id != to.id)).collect()
    }

    /// Puts them into the menu of the chat of `id`: the one by its name, of
    /// several each in a menu beside the row. While the agent works they are
    /// there, not to be chosen yet.
    pub(super) fn account_items(&self, menu: &mut Menu, id: u32) {
        let route = &self.connection;
        if !self.talks.can(route, id, ACCOUNT) {
            return;
        }
        let works = self.talks.works(route, id);
        let row = |menu: &mut Menu, title: String, to: &Profile| {
            menu.add(title, Offer::CarryAs(id, to.id.clone()));
            if works {
                menu.line("Once it has stopped");
                menu.off();
            } else if let Some(left) = left_of(route, to) {
                menu.key(&left.row);
            }
        };
        match self.other_accounts(id).as_slice() {
            [] => {}
            [to] => row(menu, format!("Continue as {}…", to.called()), to),
            several => {
                let mut sub = Menu::new();
                several.iter().for_each(|to| row(&mut sub, format!("{}…", to.called()), to));
                menu.sub("Continue as", sub);
            }
        }
    }

    /// Whether all of the chat of `id` can go on as the account `to`.
    pub(super) fn carries_to(&self, id: u32, to: &Profile) -> bool {
        self.talks.can(&self.connection, id, ACCOUNT) && self.other_accounts(id).iter().any(|other| other.id == to.id)
    }

    /// The question before all of the chat of `id` goes on as the profile
    /// `to`. `go`: "continue" is said there at once unless the person takes
    /// that off, where its plan stopped it. `brief` starts the new chat that is
    /// told what was said, in its place.
    pub(super) fn ask_carry(&mut self, view: View, id: u32, to: &str, go: bool, brief: Option<Vec<String>>) {
        let route = self.connection.clone();
        let (Some(to), Some(stands)) = (self.listed_profiles(&route).into_iter().find(|profile| profile.id == to), self.talks.before_carry(&route, id, ACCOUNT)) else { return };
        let name = to.called().to_owned();
        let words = Words { card: "carry question", cancel: "cancel", accept: "carry" };
        let lines = costs(&name, &stands, route.account(&to.id).as_deref(), left_of(&route, &to).as_ref());
        let mut question = Question::new(words, format!("Continue as {name}?"), lines, "Continue").with_other("Start with a Summary", "summary");
        if go || stands.stopped {
            question.check = Some(("Send “continue” there at once".into(), go));
        }
        let brief = brief.unwrap_or_else(|| new_tab::start_words(&to, true, &to.model, &to.effort));
        self.set_aside();
        self.ask(view, Matter::Carry { route, terminal: id, to: to.id, name, brief, short: false }, question);
        self.place();
    }

    /// The person said to: the chat's program makes the copy, and what they
    /// type from now on stays where they are until it is there.
    pub(super) fn carry_now(&mut self, view: View, asked: (Connection, u32), to: &str, name: String, go: bool) {
        let (route, terminal) = asked;
        if self.takeback.carrying.len() >= 8 {
            self.takeback.carrying.remove(0);
        }
        self.takeback.carrying.push(Asked { route: route.clone(), terminal, name, from: self.standing(), since: Instant::now() });
        self.talks.carry(&route, terminal, to, go);
        view.request_frame();
    }

    /// The copy of the chat of `terminal` goes on in Terminal `there`, as the
    /// conversation `session`: it comes in front where the person waited for
    /// it, and is in the list for one who went elsewhere.
    pub(super) fn carried_there(&mut self, view: View, route: &Connection, terminal: u32, there: u32, session: &str) {
        if let Some(bar) = self.bar.as_ref().filter(|_| route.same(&self.connection)) {
            self.talks.shows_as(route, bar, terminal, (route.name(), session));
        }
        let Some(at) = self.takeback.carrying.iter().position(|asked| asked.route.same(route) && asked.terminal == terminal) else { return };
        let asked = self.takeback.carrying.remove(at);
        if route.same(&self.connection) && asked.since.elapsed() < LED && self.stands_still(view, asked.from) {
            self.set_aside();
            self.go_to_opened(view, asked.name, there);
            self.opening_chat(self.talks.is_own(route, terminal));
        }
        view.request_frame();
    }

    /// What a chat that went elsewhere asks of the window.
    pub(super) fn carried_asks(&mut self, view: View, ask: Ask) {
        match ask {
            Ask::Open(terminal) => self.open_carried(view, terminal),
            Ask::Send { terminal, after } => self.ask_send_here(view, terminal, after),
            Ask::Again { terminal, to } => self.ask_crossing(view, terminal, &to, "", false),
            Ask::Choose { terminal, to } => self.choose_computer(view, terminal, &to),
        }
    }

    /// To where it went: in its Terminal, or in a new one where that is
    /// closed, on its computer.
    fn open_carried(&mut self, view: View, terminal: u32) {
        let route = self.connection.clone();
        let Some(there) = self.talks.carried_to(&route, terminal) else { return };
        if there.computer.is_some() {
            return self.open_across(view, there);
        }
        let mut args = vec!["resume".to_owned(), there.agent, there.session];
        if there.own {
            args.push("chat".into());
        }
        self.set_aside();
        self.resume_by(view, route, args, "conversation".into(), there.own);
    }

    /// The question before something is sent in one that goes on elsewhere.
    fn ask_send_here(&mut self, view: View, terminal: u32, after: bool) {
        let route = self.connection.clone();
        let Some(to) = self.talks.carried_as(&route, terminal) else { return self.talks.send_here(&route, terminal, after) };
        let words = Words { card: "carried question", cancel: "cancel", accept: "send-here" };
        let lines = vec![(Tone::Plain, format!("This conversation {to}. What you send here goes on from here alone: the other one does not hear of it."))];
        let question = Question::new(words, "Send it here?".to_owned(), lines, "Send Here").with_other("Open the Other", "open-other");
        self.set_aside();
        self.ask(view, Matter::SendHere { route, terminal, after, other: false }, question);
        self.place();
    }

    /// The answer to it. What is written stays in the field where the person
    /// goes to the other one.
    pub(super) fn send_here_answered(&mut self, view: View, route: &Connection, terminal: u32, after: bool, other: bool) {
        if !other {
            self.talks.send_here(route, terminal, after);
        } else if route.same(&self.connection) {
            self.open_carried(view, terminal);
        }
        view.request_frame();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::talk::carried::Stands;

    fn left(row: &str, said: &str) -> Left {
        Left { row: row.into(), said: said.into() }
    }

    #[test]
    fn the_question_says_whose_account_it_is_what_that_has_left_and_what_is_read_once_more() {
        let stands = Stands { tokens: Some(241_300.), ..Stands::default() };
        let says = |stands: &Stands, account: Option<&str>, left: Option<Left>| costs("Work", stands, account, left.as_ref()).into_iter().map(|(_, line)| line).skip(1).collect::<Vec<_>>();
        assert_eq!(
            says(&stands, Some("ada@example.com"), Some(left("62% left", "62% left · resets 18:44"))),
            ["Work is signed in as ada@example.com: 62% left · resets 18:44.", "It reads the whole conversation once more: about 241K tokens. A new chat that starts with a summary reads less, and knows less."]
        );
        assert_eq!(says(&stands, None, Some(left("used up", "used up until 22:00")))[0], "Work: used up until 22:00.");
        assert_eq!(says(&stands, Some("ada@example.com"), Some(left("not signed in", "")))[0], "Work is not signed in: its Terminal asks for that first.");
        // Nothing is said of what is not known.
        assert_eq!(says(&Stands::default(), None, None), ["It reads the whole conversation once more. A new chat that starts with a summary reads less, and knows less."]);
    }

    #[test]
    fn what_runs_in_the_background_is_named_before_since_it_stays() {
        let stands = |names: &[&str]| Stands { background: names.iter().map(|name| (*name).to_owned()).collect(), ..Stands::default() };
        let last = |names: &[&str]| costs("Work", &stands(names), None, None).pop().unwrap().1;
        assert_eq!(last(&["Run the dev server"]), "What runs in the background stays here: Run the dev server.");
        assert_eq!(last(&["Run the dev server", "Read the docs", "Look for tests", "Lint"]), "What runs in the background stays here: Run the dev server, Read the docs and 2 more.");
        assert_eq!(last(&["cargo test --offline --locked --workspace --all-targets"]), "What runs in the background stays here: cargo test --offline --locked --workspac….");
    }
}

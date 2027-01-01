//! Which conversations that go on in their Terminals a window shows as
//! chats. One is once a person chose it, until they choose again: in the
//! next window too, and in another Terminal after a reboot, as it is known
//! by its agent's session. A Helper's in a tab of its own is one from the
//! start, until they choose its console.

use crate::app::{connection::Connection, kept::{self, Lines}, sidebar::Bar};
use std::cell::RefCell;
use std::collections::HashMap;

/// No more are remembered of a computer: the one chosen first goes.
const MOST: usize = 200;

/// By computer, and how often a window of the program had chosen when this
/// one took that in last.
#[derive(Default)]
pub struct Forms(HashMap<String, Held>, u64);

thread_local! {
    /// How often the windows of the program chose, and what is chosen of each
    /// computer since the last did: what one chose holds in the others too,
    /// and none writes over it.
    static CHOSEN: RefCell<(u64, HashMap<String, Vec<String>>)> = RefCell::default();
    /// The file of each computer, which they have together too. While one
    /// cannot be read what is chosen holds as long as the program goes.
    static FILES: RefCell<HashMap<String, Lines>> = RefCell::default();
}

/// Before the name of a Helper whose console was chosen. No session of an
/// agent begins so.
const CONSOLE: &str = "-";

/// Of one computer.
#[derive(Default)]
struct Held {
    /// The sessions shown as chats, and the Helpers shown in their consoles,
    /// the last chosen last.
    chats: Vec<String>,
    /// The session of each Terminal as it was last told, and the Keeper that
    /// gave them their numbers.
    had: Vec<(u32, String)>,
    keeper: String,
    /// Those of Terminals whose program was had to show another one, and
    /// tells of none for a moment: each shows as it did until then.
    between: Vec<(u32, String)>,
}

/// The session in a line of the file, a Helper's console or not.
fn session(line: &str) -> &str {
    line.strip_prefix(CONSOLE).unwrap_or(line)
}

impl Held {
    fn of(computer: &str) -> Held {
        let (file, chats) = Lines::at(kept::path("forms", &[computer]), |line| Some(line.to_owned()));
        FILES.with_borrow_mut(|files| files.insert(computer.to_owned(), file));
        Held { chats, ..Held::default() }
    }

    /// How the conversation `session` was chosen to show: as a chat, or in
    /// its Terminal. None where neither is known to have been.
    fn chosen(&self, session: &str) -> Option<bool> {
        self.chats.iter().find_map(|kept| if kept == session { Some(true) } else { (kept.strip_prefix(CONSOLE) == Some(session)).then_some(false) })
    }

    fn choose(&mut self, session: &str, chat: bool, helper: bool) {
        self.chats.retain(|kept| self::session(kept) != session);
        match (chat, helper) {
            (true, _) => self.chats.push(session.to_owned()),
            (false, true) => self.chats.push(format!("{CONSOLE}{session}")),
            (false, false) => {}
        }
    }

    fn keep(&mut self, computer: &str) {
        self.chats.drain(..self.chats.len().saturating_sub(MOST));
        let lines: String = self.chats.iter().flat_map(|chat| [chat, "\n"]).collect();
        FILES.with_borrow_mut(|files| files.get_mut(computer).into_iter().for_each(|file| file.keep(&lines)));
        CHOSEN.with_borrow_mut(|(times, chosen)| {
            *times += 1;
            chosen.insert(computer.to_owned(), self.chats.clone());
        });
    }

    /// Takes which session each Terminal has now; whether that changed one
    /// shown as a chat. One begun anew in its Terminal, as `/clear` does,
    /// shows as the one before it did.
    fn told(&mut self, now: &[(u32, String)]) -> bool {
        if self.had == now {
            return false;
        }
        let mut changed = false;
        for (id, session) in now {
            let before = self.had.iter().find(|(had, was)| had == id && was != session);
            if let Some(chat) = before.and_then(|(_, was)| self.chats.iter_mut().find(|chat| *chat == was)) {
                session.clone_into(chat);
                changed = true;
            }
        }
        self.had = now.to_vec();
        changed
    }
}

impl Forms {
    /// Takes in what the other windows chose since, and before that the file
    /// that could not be read until now.
    fn catch_up(&mut self) {
        for (computer, held) in &mut self.0 {
            let read = FILES.with_borrow_mut(|files| files.get_mut(computer)?.again(|line| Some(line.to_owned())));
            if let Some(mut before) = read {
                before.retain(|one| held.chats.iter().all(|since| session(since) != session(one)));
                held.chats.splice(0..0, before);
                held.keep(computer);
            }
        }
        CHOSEN.with_borrow(|(times, chosen)| {
            if std::mem::replace(&mut self.1, *times) == *times {
                return;
            }
            for (computer, held) in &mut self.0 {
                if let Some(chats) = chosen.get(computer) {
                    held.chats.clone_from(chats);
                }
            }
        });
    }

    /// Takes what the computer in front tells of its conversations, and
    /// `between`, those it tells nothing of for a moment, as they were.
    pub fn sync(&mut self, route: &Connection, bar: &Bar, between: Vec<(u32, String)>) {
        self.catch_up();
        let name = route.name();
        if !self.0.contains_key(name) {
            self.0.insert(name.to_owned(), Held::of(name));
        }
        if let Some(held) = self.0.get_mut(name) {
            // Another Keeper gives each Terminal another number, which one
            // beside it had: nothing was begun anew in any of them.
            let keeper = route.numbered_by();
            if held.keeper != keeper {
                (held.keeper, held.had) = (keeper, vec![]);
            }
            held.between = between;
            let changed = if held.between.is_empty() { held.told(bar.talks()) } else { held.told(&[bar.talks(), &held.between].concat()) };
            if changed {
                held.keep(name);
            }
        }
    }

    /// Whether the conversation that goes on in Terminal `id` shows as a
    /// chat: as it was chosen, and until then a Helper's in a tab of its own
    /// does. Beside its opener a Helper shows its console.
    pub fn chat(&self, route: &Connection, bar: &Bar, id: u32) -> bool {
        self.shows(route, bar, id) == Some(true)
    }

    /// The same, none where no conversation goes on there.
    pub fn shows(&self, route: &Connection, bar: &Bar, id: u32) -> Option<bool> {
        let between = || self.0.get(route.name())?.between.iter().find(|(of, _)| *of == id).map(|(_, session)| session.as_str());
        let session = bar.talk_of(id).or_else(between)?;
        let chosen = self.0.get(route.name()).and_then(|held| held.chosen(session));
        Some(chosen.unwrap_or_else(|| bar.helper_chat(id) && bar.parent(id).is_none()))
    }

    /// A person chose how the conversation in Terminal `id` shows.
    pub fn choose(&mut self, route: &Connection, bar: &Bar, id: u32, chat: bool) {
        if let Some(session) = bar.talk_of(id) {
            self.chosen(route.name(), session, chat, bar.helper_chat(id));
        }
    }

    /// A conversation shown as a chat goes on in the copy `session` on that
    /// computer, which shows as one, too.
    pub fn goes_on(&mut self, computer: &str, session: &str) {
        self.chosen(computer, session, true, false);
    }

    fn chosen(&mut self, name: &str, session: &str, chat: bool, helper: bool) {
        self.catch_up();
        let held = self.0.entry(name.to_owned()).or_insert_with(|| Held::of(name));
        held.choose(session, chat, helper);
        held.keep(name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_conversation_begun_anew_in_its_terminal_shows_as_the_one_before() {
        let told = |of: &[(u32, &str)]| of.iter().map(|(id, session)| (*id, (*session).to_owned())).collect::<Vec<_>>();
        let mut held = Held { chats: vec!["a".into(), "b".into()], ..Held::default() };
        // After a restart the sessions are found where they are now.
        assert!(!held.told(&told(&[(3, "a"), (4, "c")])));
        assert!(held.told(&told(&[(3, "d"), (4, "e")])));
        assert_eq!(held.chats, ["d", "b"]);
        // An agent that ended and another begun later is another
        // conversation.
        assert!(!held.told(&told(&[(4, "e")])));
        assert!(!held.told(&told(&[(3, "f"), (4, "e")])));
        assert_eq!(held.chats, ["d", "b"]);
    }

    /// A conversation gone back in has another name, and its Terminal may
    /// tell of none meanwhile: it goes on as it was shown, and is not taken
    /// for one that ended.
    #[test]
    fn a_conversation_whose_terminal_tells_none_for_a_moment_shows_as_it_did() {
        let route = Connection::default();
        let name = route.name().to_owned();
        let mut forms = Forms::default();
        let held = Held { chats: vec!["a".into()], had: vec![(3, "a".into())], ..Held::default() };
        forms.0.insert(name.clone(), held);
        let bar = Bar::new(crate::app::sidebar::Shared::default());
        assert_eq!(forms.shows(&route, &bar, 3), None);
        forms.sync(&route, &bar, vec![(3, "a".into())]);
        assert_eq!((forms.shows(&route, &bar, 3), forms.chat(&route, &bar, 3)), (Some(true), true));
        assert_eq!(forms.0[&name].had, [(3, "a".to_owned())]);
        // It comes back under the other name: a chat still.
        assert!(forms.0.get_mut(&name).unwrap().told(&[(3, "b".to_owned())]));
        assert_eq!(forms.0[&name].chats, ["b"]);
        // Over, it is no conversation any more.
        forms.sync(&route, &bar, vec![]);
        assert_eq!(forms.shows(&route, &bar, 3), None);
    }

    /// As the background program was killed, each conversation came back in
    /// a Terminal whose number another one had: it was taken for one begun
    /// anew there, and two of three chats stood as Terminals from then on.
    #[test]
    fn conversations_that_come_back_under_other_numbers_show_as_they_did() {
        let route = Connection::default();
        let name = route.name().to_owned();
        let of = |first: u32| ["a", "b", "c"].iter().zip(first..).map(|(session, id)| (id, (*session).to_owned())).collect::<Vec<_>>();
        let mut forms = Forms::default();
        let held = Held { chats: vec!["a".into(), "b".into(), "c".into()], had: of(6), keeper: "7 1766600000000001".into(), ..Held::default() };
        forms.0.insert(name.clone(), held);
        let bar = Bar::new(crate::app::sidebar::Shared::default());
        forms.sync(&route, &bar, of(7));
        assert_eq!((forms.0[&name].chats.join(" ").as_str(), &forms.0[&name].had), ("a b c", &of(7)));
        assert!([7, 8, 9].iter().all(|id| forms.chat(&route, &bar, *id)));
    }

    /// Each window knows which conversations show as chats. What is chosen
    /// in one holds in the others, and none writes over what another keeps.
    #[test]
    fn what_is_chosen_in_one_window_holds_in_every_other() {
        let folder = std::env::temp_dir().join(format!("ms-forms-windows-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        kept::TESTS.with(|own| own.replace(Some(folder.clone())));
        let (route, bar) = (Connection::default(), Bar::new(crate::app::sidebar::Shared::default()));
        let (name, going) = (route.name(), || vec![(3, "a".to_owned()), (4, "b".to_owned())]);
        let [mut one, mut two] = [Forms::default(), Forms::default()];
        one.sync(&route, &bar, going());
        two.sync(&route, &bar, going());
        one.chosen(name, "a", true, false);
        two.chosen(name, "b", true, false);
        let kept = || {
            kept::settle();
            std::fs::read_to_string(kept::path("forms", &[name]).unwrap()).unwrap_or_default()
        };
        assert_eq!(kept(), "a\nb\n");
        one.sync(&route, &bar, going());
        assert_eq!([3, 4].map(|id| (one.chat(&route, &bar, id), two.chat(&route, &bar, id))), [(true, true); 2]);
        one.chosen(name, "a", false, false);
        two.sync(&route, &bar, going());
        assert_eq!((kept().as_str(), two.chat(&route, &bar, 3)), ("b\n", false));
        kept::TESTS.with(|own| own.replace(None));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_helper_chosen_to_show_its_console_does_until_chosen_again_and_an_agent_leaves_no_word() {
        let mut held = Held { chats: vec!["a".into()], ..Held::default() };
        assert_eq!((held.chosen("a"), held.chosen("h")), (Some(true), None));
        held.choose("h", false, true);
        held.choose("a", false, false);
        assert_eq!((held.chosen("a"), held.chosen("h")), (None, Some(false)));
        held.choose("h", true, true);
        assert_eq!((held.chosen("h"), held.chats.as_slice()), (Some(true), ["h".to_owned()].as_slice()));
    }

    #[test]
    fn a_chat_more_costs_none_wherever_its_writing_ends() {
        let route = Connection::default();
        kept::before_or_after(|| kept::path("forms", &[route.name()]).unwrap(), "a\n", "a\nb\n", || {
            let mut forms = Forms::default();
            forms.sync(&route, &Bar::new(crate::app::sidebar::Shared::default()), vec![(3, "a".to_owned())]);
            forms.chosen(route.name(), "b", true, false);
        });
    }

    /// It is asked for again, and comes back under what was chosen meanwhile.
    /// A line that is no text costs itself and stays.
    #[test]
    fn a_list_that_cannot_be_read_is_never_written_over_and_comes_back_once_it_can_be() {
        let folder = std::env::temp_dir().join(format!("ms-forms-unread-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        kept::TESTS.with(|own| own.replace(Some(folder.clone())));
        let (route, bar) = (Connection::default(), Bar::new(crate::app::sidebar::Shared::default()));
        let (name, going) = (route.name(), || vec![(3, "a".to_owned()), (4, "b".to_owned()), (5, "c".to_owned())]);
        let file = kept::path("forms", &[name]).unwrap();
        std::fs::create_dir_all(&file).unwrap();
        let mut forms = Forms::default();
        forms.sync(&route, &bar, going());
        forms.chosen(name, "b", false, true);
        forms.chosen(name, "c", true, false);
        kept::settle();
        assert!(file.is_dir(), "it was written over");
        std::fs::remove_dir(&file).unwrap();
        std::fs::write(&file, b"a\nno \xff text\nb").unwrap();
        FILES.with_borrow_mut(|files| files.get_mut(name).unwrap().ask_now());
        forms.sync(&route, &bar, going());
        assert_eq!([3, 4, 5].map(|id| forms.chat(&route, &bar, id)), [true, false, true]);
        kept::settle();
        assert_eq!(std::fs::read(&file).unwrap(), b"no \xff text\na\n-b\nc\n");
        kept::TESTS.with(|own| own.replace(None));
        let _ = std::fs::remove_dir_all(&folder);
    }
}

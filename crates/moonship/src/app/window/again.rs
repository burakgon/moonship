//! A window whose Core is of another login of this Mac says so as it starts,
//! and starts the Terminals again at one press (`crate::again`, ADR-0052).
//! Until then a row of the Sidebar leads to the same question.
use super::*;
use crate::again::{self, Held};
use crate::app::page;
use crate::app::question::{Question, Tone, Words};
use crate::bridge::Keeper;
use std::sync::PoisonError;

/// What the window knows of a Core of another login: nothing, where the Core
/// is of its own.
#[derive(Default)]
pub(super) struct Again {
    keeper: Option<Keeper>,
    /// Why they were not started again the last time.
    failed: Option<&'static str>,
    /// Whether what its Terminals hold was ever asked.
    looked: bool,
    /// What they hold, told by a thread of its own, and what it is asked for.
    held: Arc<Mutex<Option<Held>>>,
    then: Then,
}

/// What becomes of what the Terminals hold, once it is told.
#[derive(Default)]
enum Then {
    /// The question comes by itself.
    #[default]
    Unasked,
    /// The row was pressed.
    Asked,
    /// The person said to start again, told of this.
    Start(Held),
}

impl Again {
    /// Whether the Core the App opens with is of another login.
    pub(super) fn at_start() -> Again {
        // Told once: a Core begun since then is of this one.
        let failed = again::failed().then_some("The last try failed: Moonship’s background program did not end.");
        Again { keeper: again::elsewhere(), failed, ..Again::default() }
    }

    /// Whether there is something to ask.
    pub(super) fn waits(&self) -> bool {
        self.keeper.is_some()
    }

    fn look(&mut self, view: View, then: Then) {
        let Some(keeper) = self.keeper else { return };
        (self.looked, self.then) = (true, then);
        let (held, waker) = (self.held.clone(), view.waker());
        let _ = std::thread::Builder::new().name("again".into()).spawn(move || {
            let told = again::held(keeper);
            *held.lock().unwrap_or_else(PoisonError::into_inner) = Some(told);
            waker.wake();
        });
    }

    fn told(&self) -> Option<Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

impl Viewer {
    /// Shows the row, and asks once by itself, as soon as the list is there
    /// and it is known what the Terminals hold: but not over another
    /// question.
    pub(super) fn follow_again(&mut self, view: View) {
        let Some(keeper) = self.again.keeper.filter(|_| self.told) else { return };
        let asked = self.confirmation.as_ref().and_then(|asked| match &asked.matter {
            confirm::Matter::Again(held) => Some((held, asked.question.waits)),
            _ => None,
        });
        let there = keeper.lives();
        if self.bar.as_mut().is_some_and(|bar| bar.offer_again(there)) {
            view.request_frame();
        }
        if !there {
            // Started again meanwhile, as from another window.
            if asked.is_some() {
                self.confirmation = None;
            }
            self.again = Again::default();
            return;
        }
        // What held it up is done.
        if let Some((held, true)) = asked
            && held.kept
            && !self.block_again()
        {
            let held = held.clone();
            self.ask_again(view, held, true);
        }
        if !self.again.looked {
            self.again.look(view, Then::Unasked);
        }
        let Some(held) = self.again.told() else { return };
        match std::mem::take(&mut self.again.then) {
            Then::Start(said) if !held.beyond(&said) && !self.block_again() => self.start_again(view),
            _ if self.confirmation.is_some() => {}
            then => self.ask_again(view, held, !matches!(then, Then::Unasked)),
        }
    }

    /// The row was pressed: what the Terminals hold now is asked, then the
    /// person.
    pub(super) fn look_again(&mut self, view: View) {
        self.again.look(view, Then::Asked);
    }

    /// The person said to start again. What began since they were told what
    /// ends is told first.
    pub(super) fn again_answered(&mut self, view: View, said: Held) {
        self.again.look(view, Then::Start(said));
    }

    fn ask_again(&mut self, view: View, held: Held, pressed: bool) {
        let bar = self.local_bar().map(|(_, bar)| bar);
        let named = |id: u32| bar.map_or_else(|| format!("Terminal {id}"), |bar| upkeep::short(&bar.name(id)));
        let pages = self.bar.iter().chain(self.fleet.every_bar().map(|(_, _, bar, _)| bar)).any(|bar| bar.browsers.keys().next().is_some());
        let own = Own { documents: self.has_documents(), pages };
        let blocked = self.block_again();
        let words = Words { card: "again card", cancel: "later", accept: "again" };
        let mut question = Question::new(words, "Start the Terminals again?".into(), lines(&held, named, own, blocked, self.again.failed), "Start Again").declining("Later");
        question.waits = blocked || !held.kept;
        if !pressed {
            question.unasked();
        }
        self.set_aside();
        self.ask(view, confirm::Matter::Again(held), question);
        self.place();
    }

    /// What quitting would lose or cut short, as an update's restart waits
    /// for it.
    fn block_again(&self) -> bool {
        self.block_restart() || self.starting.underway() || self.still_leaving().is_some()
    }

    /// Quits, and has a helper end the Core of the other login and open the
    /// App: as after an update, but that the Terminals end.
    fn start_again(&mut self, view: View) {
        let Some(bundle) = self.updater.as_ref().filter(|_| self.relaunched.is_none()).map(|updater| updater.bundle().to_owned()) else { return };
        if let Err(e) = self.open_anew(view, &bundle, self.again.keeper) {
            eprintln!("moonship: the Terminals cannot be started again: {e}");
            (self.relaunched, self.again.failed) = (None, Some("The last try failed: Moonship cannot open itself anew."));
            self.look_again(view);
        }
    }
}

/// The tabs that are the window's alone and go with it: any with a file or
/// with changes, and any with a page of the browser.
#[derive(Clone, Copy, Default)]
struct Own {
    documents: bool,
    pages: bool,
}

/// What the question says: where the Terminals run, what is to be done
/// before, what ends, what is lost, and what comes back. A Terminal is
/// `named` as in the list.
fn lines(held: &Held, named: impl Fn(u32) -> String, own: Own, blocked: bool, failed: Option<&str>) -> Vec<(Tone, String)> {
    let mut lines = vec![(Tone::Plain, "They run in an earlier login of this Mac. There ssh, the keychain and some sign-ins may not work.".to_owned())];
    lines.extend(failed.map(|why| (Tone::Failed, why.to_owned())));
    if blocked {
        lines.push((Tone::Failed, "Save edits and finish drafts first.".into()));
    }
    if !held.kept {
        lines.push((Tone::Failed, "Your tabs could not be kept for the next start. Make room on the disk first.".into()));
    }
    match &held.working[..] {
        [] => {}
        [(_, one)] => lines.push((Tone::Busy, format!("{one} is still working."))),
        many => lines.push((Tone::Busy, format!("{} agents are still working.", many.len()))),
    }
    lines.extend(page::names_that(&held.running, "is still running.", "are still running.").map(|running| (Tone::Busy, running)));
    match held.unsent[..] {
        [] => {}
        [one] => lines.push((Tone::Lost, format!("What you typed in “{}” and did not send is lost.", named(one)))),
        ref many => lines.push((Tone::Lost, format!("What you typed in {} Terminals and did not send is lost.", many.len()))),
    }
    // Then nothing of any Terminal comes back, and it waits.
    if !held.kept {
        return lines;
    }
    match held.gone.len() {
        0 => {}
        1 => lines.push((Tone::Lost, "The tab of a temp project does not come back. Its folder stays.".into())),
        n => lines.push((Tone::Lost, format!("The {n} tabs of temp projects do not come back. Their folders stay."))),
    }
    match held.apart[..] {
        [] => {}
        [one] => lines.push((Tone::Plain, format!("The conversation in “{}” does not come back by itself.", named(one)))),
        ref many => lines.push((Tone::Plain, format!("The conversations in {} Terminals do not come back by themselves.", many.len()))),
    }
    let own = match (own.documents, own.pages) {
        (false, false) => None,
        (true, false) => Some("Tabs with files or changes do not come back."),
        (false, true) => Some("Browser tabs do not come back."),
        (true, true) => Some("Browser tabs and tabs with files or changes do not come back."),
    };
    lines.extend(own.map(|own| (Tone::Plain, own.to_owned())));
    if !held.back.is_empty() {
        let tabs = if held.gone.is_empty() && own.is_none() { "Your tabs" } else { "Your other tabs" };
        let conversations = match (held.conversations, held.apart.is_empty()) {
            (false, _) => "",
            (true, true) => " and your agents’ conversations",
            (true, false) => " and your other agents’ conversations",
        };
        lines.push((Tone::Plain, format!("{tabs}{conversations} come back. The text in the Terminals does not.")));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quiet() -> Held {
        Held { back: vec![1, 2], conversations: true, kept: true, ..Held::default() }
    }

    fn named(id: u32) -> String {
        ["", "Fix login", "Tests"][id as usize].into()
    }

    /// What is said after where the Terminals run.
    fn said(held: &Held) -> Vec<String> {
        lines(held, named, Own::default(), false, None).into_iter().skip(1).map(|(_, line)| line).collect()
    }

    #[test]
    fn with_nothing_at_work_the_question_says_where_they_run_and_what_comes_back() {
        assert_eq!(lines(&quiet(), named, Own::default(), false, None), [
            (Tone::Plain, "They run in an earlier login of this Mac. There ssh, the keychain and some sign-ins may not work.".to_owned()),
            (Tone::Plain, "Your tabs and your agents’ conversations come back. The text in the Terminals does not.".to_owned()),
        ]);
        // No conversation is promised where none comes back.
        assert_eq!(said(&Held { conversations: false, ..quiet() }), ["Your tabs come back. The text in the Terminals does not."]);
    }

    #[test]
    fn what_ends_is_named_a_program_several_and_the_agents_at_work() {
        let running = |names: &[&str]| said(&Held { running: names.iter().map(|name| (*name).into()).collect(), ..quiet() }).swap_remove(0);
        assert_eq!(running(&["npm"]), "npm is still running.");
        assert_eq!(running(&["npm", "cargo"]), "npm and cargo are still running.");
        assert_eq!(running(&["npm", "cargo", "vim", "top"]), "npm, cargo and 2 more are still running.");
        let working = |names: &[&str]| said(&Held { working: names.iter().map(|name| (7, (*name).into())).collect(), ..quiet() }).swap_remove(0);
        assert_eq!(working(&["Claude Code"]), "Claude Code is still working.");
        assert_eq!(working(&["Claude Code", "Codex", "Claude Code"]), "3 agents are still working.");
    }

    #[test]
    fn what_does_not_come_back_is_said_and_nothing_is_promised_that_is_not_kept() {
        let temps = |ids: &[u32]| said(&Held { gone: ids.to_vec(), ..quiet() }).swap_remove(0);
        assert_eq!(temps(&[3]), "The tab of a temp project does not come back. Its folder stays.");
        assert_eq!(temps(&[3, 4]), "The 2 tabs of temp projects do not come back. Their folders stay.");
        // Of temp projects alone, no tab is said to come back.
        assert_eq!(said(&Held { gone: vec![3], back: vec![], ..quiet() }).len(), 1);
        let unsent = |ids: &[u32]| lines(&Held { unsent: ids.to_vec(), ..quiet() }, named, Own::default(), false, None).swap_remove(1);
        assert_eq!(unsent(&[1]), (Tone::Lost, "What you typed in “Fix login” and did not send is lost.".to_owned()));
        assert_eq!(unsent(&[1, 2]), (Tone::Lost, "What you typed in 2 Terminals and did not send is lost.".to_owned()));
        // An agent that told no way back, alone and beside others.
        let apart = |ids: &[u32], conversations| said(&Held { apart: ids.to_vec(), conversations, ..quiet() });
        assert_eq!(apart(&[2], false), ["The conversation in “Tests” does not come back by itself.", "Your tabs come back. The text in the Terminals does not."]);
        assert_eq!(apart(&[1, 2], true), ["The conversations in 2 Terminals do not come back by themselves.", "Your tabs and your other agents’ conversations come back. The text in the Terminals does not."]);
        // The window's own tabs.
        let own = |documents, pages| lines(&quiet(), named, Own { documents, pages }, false, None).into_iter().skip(1).map(|(_, line)| line).collect::<Vec<_>>();
        let rest = "Your other tabs and your agents’ conversations come back. The text in the Terminals does not.";
        assert_eq!(own(true, false), ["Tabs with files or changes do not come back.", rest]);
        assert_eq!(own(false, true), ["Browser tabs do not come back.", rest]);
        assert_eq!(own(true, true), ["Browser tabs and tabs with files or changes do not come back.", rest]);
        // A disk that took nothing: no tab is promised.
        let full = said(&Held { kept: false, gone: vec![1, 2], back: vec![], ..quiet() });
        assert_eq!(full, ["Your tabs could not be kept for the next start. Make room on the disk first."]);
    }

    #[test]
    fn what_to_do_first_and_that_the_last_try_failed_stand_before_what_ends() {
        let told = lines(&Held { running: vec!["npm".into()], ..quiet() }, named, Own::default(), true, Some("The last try failed."));
        let first: Vec<&str> = told[1..4].iter().map(|(_, line)| line.as_str()).collect();
        assert_eq!(first, ["The last try failed.", "Save edits and finish drafts first.", "npm is still running."]);
    }
}

//! The Keeper of this computer ended under an open window, and every program
//! in the Terminals with it (ADR-0061). One that was killed gives way to
//! another by itself: the tabs come back as after a restart, the window goes
//! over to them, and says once what happened. After `moonship shutdown` a
//! button begins it. What stands in the way of the next one may pass: it is
//! tried again by itself, ever more slowly, and the button does it at once
//! (ADR-0094).
use super::computers::{Doing, Then};
use super::*;
use crate::app::pull_page::PullPage;
use crate::app::question::{Question, Tone, Words};
use crate::bridge::Keeper;

/// How long the window waits before it begins another: a computer that shuts
/// down ends the window too within that, and what ended has gone.
const REST: Duration = Duration::from_millis(1500);
/// One that ends again within this is not begun over and over, but after
/// another minute.
const SOON: Duration = Duration::from_secs(60);
/// The pause after one that could not be begun, and the longest.
const PAUSE: Duration = Duration::from_secs(1);
const LONGEST: Duration = Duration::from_secs(30);
const BRINGS_BACK: &str = "Moonship’s background program ended. Bringing your tabs back…";

#[derive(Default)]
pub(super) struct Ended {
    seen: Option<Seen>,
    /// When the window last began another by itself.
    began: Option<Instant>,
}

struct Seen {
    /// The way that led to it.
    route: Connection,
    since: Instant,
    step: Step,
    /// How many Terminals it held, and how many of them do not come back:
    /// those without a project where no agent has a conversation.
    held: usize,
    shells: usize,
    /// Nobody meant it to end.
    killed: bool,
    /// When the next one is begun without a press, where it waits for one or is
    /// gone before the window was at it; and the pause after that.
    again: Option<Instant>,
    pause: Duration,
    /// The one that runs and was asked for the tabs in vain: it is asked once
    /// more after the pause.
    failed: Option<Keeper>,
    /// It was said why the next one does not begin.
    told: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Rests,
    /// Another is begun, and the tabs are brought back.
    Begins,
    /// The window goes over to it.
    Returns,
    /// The person is to say so.
    Waits,
}

impl Viewer {
    /// The way to this computer, in front or not.
    fn local_route(&self) -> Option<&Connection> {
        if self.connection.remote() { self.fleet.local() } else { Some(&self.connection) }
    }

    /// Notices that this computer's Keeper ended, and leads over to the next.
    /// Before the computers are looked at, which lets go of the way to the
    /// one that ended.
    pub(super) fn tend_ended(&mut self, view: View) {
        if self.ended.seen.is_none() {
            let Some(route) = self.local_route().filter(|route| !route.hears() && route.ended()).cloned() else { return };
            self.keeper_ended(view, route);
        }
        let front = !self.connection.remote();
        let there = match front {
            true => self.told && !self.connection.stale(),
            false => self.fleet.reaches("local"),
        };
        // The one that was asked for the tabs: any other has none of them yet.
        let asked = self.fleet.asked_for_tabs();
        let next = self.local_route().filter(|route| route.leads_to(asked)).cloned();
        let Some(seen) = &self.ended.seen else { return };
        if there && (front || seen.step == Step::Returns) && next.is_some_and(|route| !route.same(&seen.route)) {
            return self.keeper_back(view);
        }
        let (step, since, again, failed) = (seen.step, seen.since, seen.again, seen.failed);
        match step {
            Step::Rests => match REST.checked_sub(since.elapsed()) {
                Some(left) => view.waker().wake_after(left + Duration::from_millis(1)),
                None => {
                    self.ended.began = Some(Instant::now());
                    self.begin_keeper(view);
                }
            },
            // Begun by another program meanwhile, as by a command: it has no tab
            // before it is asked. Or it is time to try once more.
            Step::Waits if again.is_some_and(|at| at <= Instant::now()) || Keeper::current().is_ok_and(|now| failed != Some(now)) => self.begin_keeper(view),
            // It ended too, before the window was at it. One that was shut down
            // meanwhile is waited for here as well. And where a phone or a
            // command began another by now, that one is asked for the tabs.
            Step::Returns if again.is_some_and(|at| at <= Instant::now()) && Keeper::gone() || Keeper::current().is_ok_and(|now| asked != Some(now)) => {
                self.fleet.take_back_visit("local");
                if Keeper::named().is_ok() {
                    self.ended.began = Some(Instant::now());
                    self.begin_keeper(view);
                } else if let Some(seen) = &mut self.ended.seen {
                    (seen.step, seen.again) = (Step::Waits, None);
                    view.request_frame();
                }
            }
            // A card in front holds the way over up.
            Step::Returns if front && self.free_to_go(view, "local") => self.fleet.visit(view, "local", Then::Show),
            _ => {}
        }
    }

    fn keeper_ended(&mut self, view: View, route: Connection) {
        let front = self.connection.same(&route);
        let bar = if front { self.bar.as_ref() } else { self.fleet.bar(&route) };
        let held: Vec<u32> = bar.map(|bar| bar.ids().into_iter().filter(|&id| bar.terminal_facts(id).is_some()).collect()).unwrap_or_default();
        let alone = |bar: &Bar, id: u32| bar.workspace_of(id).is_some_and(|ws| ws.temp && !bar.projects.offers.kept(&ws.id));
        let shells = held.iter().filter(|&&id| bar.is_some_and(|bar| alone(bar, id))).count();
        let killed = route.killed();
        let step = if killed && self.ended.began.is_none_or(|at| at.elapsed() > SOON) { Step::Rests } else { Step::Waits };
        eprintln!("moonship: the Keeper of this computer ended, {}", if killed { "killed" } else { "shut down" });
        route.comes_no_more();
        self.terminals_ended(view, &route);
        let again = (killed && step == Step::Waits).then(|| Instant::now() + SOON);
        if again.is_some() {
            view.waker().wake_after(SOON + Duration::from_millis(1));
        }
        self.ended.seen = Some(Seen { route, since: Instant::now(), step, held: held.len(), shells, killed, again, pause: PAUSE, failed: None, told: false });
        view.request_frame();
    }

    /// What was about the Terminals of a Keeper that ended goes, and what was
    /// written stays.
    pub(super) fn terminals_ended(&mut self, view: View, route: &Connection) {
        if self.connection.same(route) {
            (self.finding, self.agent_picker, self.renaming, self.setting_up) = (None, None, None, None);
            self.leave_front(view);
        }
        self.keep_reviews(route);
    }

    /// A person has another begun, where that waits for them.
    pub(super) fn start_keeper(&mut self, view: View) {
        if let Some(seen) = self.ended.seen.as_mut().filter(|seen| seen.step == Step::Waits) {
            seen.told = false;
            self.begin_keeper(view);
        }
    }

    /// Begins another Keeper, and has it bring the tabs back.
    fn begin_keeper(&mut self, view: View) {
        let Some(seen) = &mut self.ended.seen else { return };
        seen.step = Step::Begins;
        self.fleet.run(view, "local".into(), Doing::Connect);
        view.request_frame();
    }

    /// Another Keeper runs, with the tabs, or could not be begun: the window
    /// of its own that `asked` for it says why.
    pub(super) fn keeper_begun(&mut self, view: View, begun: Result<(), String>, asked: Option<View>) {
        let Some(seen) = self.ended.seen.as_mut().filter(|seen| seen.step == Step::Begins) else { return };
        seen.step = if begun.is_ok() { Step::Returns } else { Step::Waits };
        seen.again = Some(Instant::now() + seen.pause);
        view.waker().wake_after(seen.pause + Duration::from_millis(1));
        seen.pause = (2 * seen.pause).min(LONGEST);
        if let Err(why) = begun {
            seen.failed = Keeper::current().ok();
            // The word at the window's bottom goes on to say it.
            if !std::mem::replace(&mut seen.told, true) {
                self.failed_where_asked(view, asked, format!("Moonship’s background program does not start: {why}"));
            }
        }
        self.tend_ended(view);
    }

    /// The window is at the next one. Said once, and not to a person who
    /// ended it, or had nothing open.
    fn keeper_back(&mut self, view: View) {
        if self.confirmation.is_some() {
            return;
        }
        let Some(seen) = self.ended.seen.take() else { return };
        if seen.killed && seen.held > 0 {
            let says = lines(seen.held, seen.shells);
            // A person who has a window of its own of this computer before
            // them reads it there, once that is at the next one too.
            match windows::front_beside(view, seen.route.name()) {
                Some(front) => {
                    let _ = windows::tell(front.view, windows::Word::Ended(says));
                }
                None => self.say_ended(view, says),
            }
        }
        view.request_frame();
    }

    pub(super) fn say_ended(&mut self, view: View, says: Vec<(Tone, String)>) {
        let words = Words { card: "ended card", cancel: "", accept: "ok" };
        let mut question = Question::told(words, "Moonship’s background program ended".into(), says, "OK");
        question.unasked();
        self.ask(view, confirm::Matter::Told, question);
    }

    /// What goes on, as the word at the window's bottom says it, and whether
    /// it has a button that begins another. A window of its own says what the
    /// main one does.
    pub(super) fn ended_word(&self) -> Option<(&'static str, bool)> {
        if !self.main() {
            // Until this one is at the next too, where the main one is.
            let goes_over = || windows::way(self.connection.name()).is_some_and(|way| !way.same(&self.connection));
            return windows::ended().or_else(|| goes_over().then_some((BRINGS_BACK, false)));
        }
        self.keeper_word().filter(|_| self.ended.seen.as_ref().is_some_and(|seen| seen.route.same(&self.connection)))
    }

    /// The same, whichever computer is in front.
    pub(super) fn keeper_word(&self) -> Option<(&'static str, bool)> {
        Some(match self.ended.seen.as_ref()?.step {
            Step::Waits => ("Moonship’s background program has ended", true),
            _ => (BRINGS_BACK, false),
        })
    }

    /// Whether this computer's tabs are there: not where its Keeper ended,
    /// and the next one has yet to bring them back.
    pub(super) fn tabs_are_back(&self) -> bool {
        self.ended.seen.as_ref().is_none_or(|seen| seen.step == Step::Returns)
    }

    /// What the window holds of the computer in front goes on with this way
    /// to it, where it came by one before.
    pub(super) fn carry_over(&mut self) {
        let here = &self.connection;
        let before = |page: &&mut PullPage| page.connection.name() == here.name() && !page.connection.same(here);
        for page in self.pull_page.iter_mut().chain(&mut self.pull_pages).filter(before) {
            page.connection = here.clone();
        }
        self.move_files();
    }
}

/// What ended, what is gone with it, and what is back.
fn lines(held: usize, shells: usize) -> Vec<(Tone, String)> {
    let mut lines = vec![(Tone::Plain, "Every program in the Terminals ended with it, and the text in them is gone.".to_owned())];
    match shells {
        0 => {}
        1 => lines.push((Tone::Plain, "The tab of a shell without a project did not come back. Its folder is still there.".into())),
        n => lines.push((Tone::Plain, format!("The {n} tabs of shells without a project did not come back. Their folders are still there."))),
    }
    if held > shells {
        let tabs = if shells == 0 { "Your tabs" } else { "Your other tabs" };
        lines.push((Tone::Plain, format!("{tabs} and chats are back, with what you had written there and not sent. Agents are back in their conversations where they can be.")));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_ended_is_said_with_what_is_back_and_no_tab_is_promised_that_is_not() {
        let said = |held, shells| lines(held, shells).into_iter().skip(1).map(|(_, line)| line).collect::<Vec<_>>();
        let rest = "and chats are back, with what you had written there and not sent. Agents are back in their conversations where they can be.";
        assert_eq!(said(3, 0), [format!("Your tabs {rest}")]);
        assert_eq!(said(3, 1), ["The tab of a shell without a project did not come back. Its folder is still there.".to_owned(), format!("Your other tabs {rest}")]);
        assert_eq!(said(2, 2), ["The 2 tabs of shells without a project did not come back. Their folders are still there."]);
    }
}

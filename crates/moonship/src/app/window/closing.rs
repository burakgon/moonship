//! What a person closes ends a little later. The tab leaves the strip at
//! once and "Closed “zsh” · Undo" stands in the window's corner; its program
//! goes on until that line goes, so Undo brings the tab back as it was and
//! nothing is ever started anew. The window holds the close back by itself,
//! as the phones do: for the computer, and for every other screen, the tab
//! is there until it is ended, and a window that is lost leaves it there.
use super::*;
use super::floating::Shown;
use crate::app::question::{Question, Tone, Words};
use crate::app::{browser_pane::number_there, icons::Icon, shown, sidebar::{Goes, Stood}, talk::{self, Written}};

/// How long a closed tab can be brought back.
pub(super) const UNDO_FOR: Duration = Duration::from_secs(8);
/// How long a window that quits waits for its computers to say that they
/// ended what was closed: a request still on its way would go with it.
pub(super) const LAST_WORD: Duration = Duration::from_secs(2);
/// How long a page has to say whether its site asks before it is left, and
/// to go once it is told to.
const PAGE_SAYS: Duration = Duration::from_millis(400);
const PAGE_GOES: Duration = Duration::from_millis(1500);

/// Whether the site of a page asks before it is left, as Chromium would find
/// it: only once the person did something in it, and by the answer of the
/// page and of its frames to the event it asks on.
const ASKS: &str = "(() => {
  const asks = w => {
    try {
      if (w.navigator.userActivation?.hasBeenActive !== false) {
        const e = w.document.createEvent('BeforeUnloadEvent');
        e.initEvent('beforeunload', false, true);
        w.dispatchEvent(e);
        if (e.defaultPrevented || typeof e.returnValue === 'string' && e.returnValue !== '') return true;
      }
    } catch {}
    for (let i = 0; i < w.length; i++) if (asks(w[i])) return true;
    return false;
  };
  return asks(window);
})()";

#[derive(Default)]
pub(super) struct Closings {
    /// What was closed while it can be brought back, the last one last: the
    /// line in the corner offers that one, and the one before it after.
    held: Vec<Held>,
    /// What is being ended, until its computer says so.
    ending: Vec<Ending>,
    /// The pages asked whether their sites ask before they are left.
    asked: Option<PagesAsked>,
    /// The pages told to go, and since when.
    leaving: Vec<(u32, Instant)>,
    /// How many times pages were closed: what one press closed comes back
    /// together.
    presses: u32,
}

/// What of them goes to another window with its workspace: what can be
/// brought back, with the line that offers it where that is of the last of
/// them, and what is on its way out.
#[derive(Default)]
pub(super) struct Part {
    held: Vec<Held>,
    line: Option<Shown>,
    ending: Vec<Ending>,
    asked: Option<PagesAsked>,
    leaving: Vec<(u32, Instant)>,
}

/// A tab closed here, or several at once, whose programs still go on.
struct Held {
    /// The computer it is on, by the connection it was closed over.
    route: Connection,
    name: String,
    /// The line that offers it back.
    says: (Icon, String),
    what: What,
    stood: Stood,
    /// What stood in the fields of its chats, put aside in the drafts of
    /// their project.
    written: Vec<Written>,
    /// Which press closed it: 0 for one that closed nothing beside it.
    press: u32,
}

enum What {
    /// Terminals, in the order they close, and what ends them.
    Terminals { ids: Vec<u32>, requests: Vec<Request> },
    /// A page of the browser, and whether it is silent only while it is out
    /// of sight.
    Page { number: u32, hushed: bool },
}

impl What {
    fn terminals(&self) -> &[u32] {
        match self {
            What::Terminals { ids, .. } => ids,
            What::Page { .. } => &[],
        }
    }
}

struct Ending {
    held: Held,
    /// How many answers are still to come.
    left: usize,
    answers: mpsc::Receiver<(Request, Reply)>,
}

impl Ending {
    /// Whether it ended, once that is known, or why not: with no reason
    /// where the connection was cut with the request on its way.
    fn ended(&mut self) -> Option<Result<(), Option<String>>> {
        while self.left > 0 {
            match self.answers.try_recv() {
                Ok((request, reply)) => match refused(&request, &reply) {
                    Some(reason) => return Some(Err(Some(reason))),
                    None => self.left -= 1,
                },
                Err(mpsc::TryRecvError::Empty) => return None,
                Err(mpsc::TryRecvError::Disconnected) => return Some(Err(None)),
            }
        }
        Some(Ok(()))
    }
}

/// Pages that close together, each asked by itself.
struct PagesAsked {
    until: Instant,
    pages: Vec<PageAsked>,
}

struct PageAsked {
    number: u32,
    /// Whether its site asks, once that is known.
    asks: Option<bool>,
    answer: Option<mpsc::Receiver<Result<Vec<u8>, String>>>,
}

impl PageAsked {
    /// Takes in what the page said, or that it said nothing until its time was
    /// `over`: then it does not ask.
    fn hear(&mut self, over: bool) {
        if self.asks.is_none() {
            self.asks = match self.answer.as_ref().map(mpsc::Receiver::try_recv) {
                Some(Ok(answer)) => Some(answer.is_ok_and(|told| told.trim_ascii() == b"true")),
                Some(Err(mpsc::TryRecvError::Empty)) if !over => None,
                _ => Some(false),
            };
        }
    }
}

pub(super) fn closed(name: &str) -> String {
    format!("Closed “{name}”")
}

/// What the line adds of a chat that closed with something written in it.
const ASIDE: &str = "What you wrote is in the project’s drafts.";

impl Viewer {
    /// Takes out what goes to another window; `pages` are the browser's
    /// numbers of those that go.
    pub(super) fn closings_part(&mut self, view: View, route: &Connection, goes: &Goes, pages: &[u32]) -> Part {
        let of = |held: &Held| {
            held.route.same(route)
                && match &held.what {
                    What::Terminals { ids, .. } => ids.iter().any(|&id| goes.has(id)),
                    What::Page { number, .. } => pages.contains(number),
                }
        };
        let last = self.closings.held.last().is_some_and(of);
        let held = self.closings.held.extract_if(.., |held| of(held)).collect();
        let line = if last { self.take_undo() } else { None };
        // What was closed here before it is offered now.
        if last {
            self.offer_last(view);
        }
        Part {
            held,
            line,
            ending: self.closings.ending.extract_if(.., |ending| of(&ending.held)).collect(),
            asked: self.closings.asked.take_if(|asked| asked.pages.iter().any(|page| pages.contains(&page.number))),
            leaving: self.closings.leaving.extract_if(.., |(number, _)| pages.contains(number)).collect(),
        }
    }

    /// Puts it in; `turned` are the row keys that pages have now for those
    /// they had.
    pub(super) fn join_closings(&mut self, view: View, part: Part, turned: &[(u32, u32)]) {
        let Part { mut held, line, ending, asked, leaving } = part;
        if !held.is_empty() {
            held.iter_mut().for_each(|held| held.stood.turn(turned));
            self.closings.held.append(&mut held);
            if let Some(line) = line {
                self.withdraw_undo();
                self.put_undo(view, line);
            } else {
                self.offer_last(view);
            }
        }
        self.closings.ending.extend(ending);
        self.closings.asked = asked.or(self.closings.asked.take());
        self.closings.leaving.extend(leaving);
    }

    /// Takes in what is to be shown of a computer's list from now on.
    fn show_list_of(&mut self, view: View, route: &Connection) {
        if self.connection.same(route) {
            self.take_told(view);
        } else {
            if let Some(bar) = self.fleet.bar_mut(route) {
                bar.take();
            }
            self.update_groups(view);
        }
    }

    /// Closes Terminals of a computer together, with `helpers` of theirs: at
    /// once for the eye, and for good once the line that offers them back
    /// goes. What was written in their chats goes into the drafts of the
    /// project; where it cannot, the user is asked first, unless that was
    /// `asked` already. From the row of a computer that is not in front too:
    /// the user stays where they are, then and as they take it back. The
    /// `pages` of a row go with them, and not before: a question about it may
    /// be answered with Cancel.
    pub(super) fn close_terminals(&mut self, view: View, route: &Connection, ids: &[u32], helpers: &[u32], pages: &[u32], asked: bool) {
        let here = self.connection.same(route);
        let Some(bar) = (if here { self.bar.as_mut() } else { self.fleet.bar_mut(route) }) else { return };
        let Some(&first) = ids.first() else { return };
        // One made a tab of its own while the question stood stays open.
        let theirs: Vec<u32> = ids.iter().flat_map(|&id| bar.helpers_of(id)).collect();
        let helpers: Vec<u32> = helpers.iter().copied().filter(|id| theirs.contains(id)).collect();
        let (name, icon) = (bar.closing_name(ids), bar.kind(first));
        let requests = ids.iter().map(|&id| match &helpers[..] {
            [] => Request::Close { id, helpers: false },
            helpers => Request::CloseWith { id, helpers: helpers.to_vec() },
        });
        let requests = requests.collect();
        // Those a Helper opened close before it, as their computer has it.
        let all: Vec<u32> = helpers.iter().rev().chain(ids).copied().collect();
        let mut written = self.talks.written(route, bar, &all, |id| bar.drafts_go_to(id, &all));
        if let Err(why) = talk::put_aside(&mut written)
            && !asked
        {
            let lines = vec![(Tone::Lost, "What you wrote there and did not send is lost.".into()), (Tone::Plain, why)];
            let words = Words { card: "close card", cancel: "cancel", accept: "confirm" };
            let question = Question::new(words, format!("Close “{name}”?"), lines, "Close");
            self.set_aside();
            self.ask(view, confirm::Matter::Close { route: route.clone(), ids: ids.to_vec(), helpers, pages: pages.to_vec(), lost: true }, question);
            return self.place();
        }
        if here {
            self.close_pages(view, pages);
        }
        let Some(bar) = (if here { self.bar.as_mut() } else { self.fleet.bar_mut(route) }) else { return };
        let aside = written.iter().any(Written::is_aside);
        let (front, mut stood) = (bar.focus(), bar.stood(&all));
        stood.front = stood.front.filter(|_| here);
        bar.conceal(&all);
        self.show_list_of(view, route);
        // What came in front is what the user looks at now, for the computer
        // and its other screens too.
        if let Some(bar) = self.bar.as_mut().filter(|_| here)
            && let Some(now) = bar.focus().filter(|now| Some(*now) != front)
        {
            bar.wants_focus(now);
            let _ = self.requests.send((Request::Focus { id: now }, None));
        }
        let says = if aside { format!("{}. {ASIDE}", closed(&name)) } else { closed(&name) };
        self.closings.held.push(Held { route: route.clone(), name, says: (icon, says), what: What::Terminals { ids: all, requests }, stood, written, press: 0 });
        self.offer_last(view);
    }

    /// The line in the corner is of what was closed last of all that can
    /// still be brought back.
    fn offer_last(&mut self, view: View) {
        self.withdraw_undo();
        if let Some((icon, says)) = self.closings.held.last().map(|held| held.says.clone()) {
            self.offer_undo(view, icon, says);
        }
    }

    /// Closes the browser of the project in front with its pages. Those that
    /// other windows show stay open there, and are what a press closes where
    /// there are no others.
    pub(super) fn close_browser(&mut self, view: View) {
        let Some(bar) = &self.bar else { return };
        let pages = bar.browser_pages();
        let own: Vec<u32> = pages.iter().copied().filter(|&key| !bar.is_elsewhere(key)).collect();
        self.close_pages(view, if own.is_empty() { &pages } else { &own });
    }

    /// Closes a page, as its cross or ⌘W does: whether it is one.
    pub(super) fn close_page(&mut self, view: View, key: u32) -> bool {
        let page = self.bar.as_ref().is_some_and(|bar| bar.browsers.page(key).is_some());
        self.close_pages(view, &[key]);
        page
    }

    /// Closes pages, by their row keys, for one press of the person's: they
    /// come back together, too. One whose site asks before it is left stays
    /// for that while it is looked at; any other goes out of sight, and is
    /// closed once the line that offers it back goes.
    pub(super) fn close_pages(&mut self, view: View, keys: &[u32]) {
        let Some(bar) = &self.bar else { return };
        let numbers: Vec<u32> = keys.iter().filter_map(|&key| bar.browsers.page(key)).collect();
        if numbers.is_empty() {
            return;
        }
        if let Some(mut asked) = self.closings.asked.take() {
            if numbers.iter().all(|number| asked.pages.iter().any(|page| page.number == *number)) {
                self.closings.asked = Some(asked);
                return;
            }
            // Those pressed before wait for no answer any longer.
            asked.pages.iter_mut().for_each(|page| page.hear(true));
            self.leave_sites(view, asked.pages);
        }
        let near = self.bar.as_ref().and_then(Bar::focus).unwrap_or_default();
        let asked = numbers.into_iter().map(|number| {
            // One that another window shows has no site here to ask.
            let known = if number_there(number).is_some() { Some(false) } else { super::pages::stand_in(|browser| browser.asks(number)) };
            let answer = if known.is_some() { None } else { self.ask_page(view, number, near, ASKS, PAGE_SAYS).ok() };
            PageAsked { number, asks: known.or(answer.is_none().then_some(false)), answer }
        });
        let pages: Vec<PageAsked> = asked.collect();
        if pages.iter().all(|page| page.asks.is_some()) {
            return self.leave_sites(view, pages);
        }
        self.closings.asked = Some(PagesAsked { until: Instant::now() + PAGE_SAYS, pages });
        view.waker().wake_after(PAGE_SAYS + Duration::from_millis(5));
    }

    /// Those whose sites do not ask go out of sight together; the first whose
    /// site does is looked at, for that.
    fn leave_sites(&mut self, view: View, pages: Vec<PageAsked>) {
        let Some(bar) = &self.bar else { return };
        // One that closed by itself meanwhile is not there to be left.
        let mut there: Vec<(u32, u32, bool)> = pages.iter().filter_map(|page| Some((page.number, bar.browsers.key(page.number)?, page.asks == Some(true)))).collect();
        let asking = there.iter().find(|(.., asks)| *asks).copied();
        there.retain(|(.., asks)| !asks);
        self.closings.presses += 1;
        let press = self.closings.presses;
        let says = |name: &str| if there.len() == 1 { closed(name) } else { format!("Closed {} pages", there.len()) };
        let held: Vec<Held> = there
            .iter()
            .map(|&(number, key, _)| {
                let hushed = number_there(number).is_none() && bar.browsers.state(key).is_none_or(|state| !state.muted);
                let name = bar.name(key).into_owned();
                let says = (Icon::Browser, says(&name));
                Held { route: self.connection.clone(), name, says, what: What::Page { number, hushed }, stood: bar.stood(&[key]), written: Vec::new(), press }
            })
            .collect();
        self.pages_leave(view, &there.iter().map(|&(number, ..)| number).collect::<Vec<_>>(), true);
        for held in held {
            if let What::Page { number, hushed: true } = held.what {
                let _ = self.browser(view, &format!("perform {number} mute"));
            }
            self.closings.held.push(held);
        }
        if !there.is_empty() {
            self.offer_last(view);
        }
        if let Some((number, key, _)) = asking {
            if self.bar.as_ref().is_some_and(|bar| bar.browsers.active != Some(number)) {
                self.look_at(view, key);
            }
            if let Some(bar) = &mut self.bar {
                bar.browsers.closing = Some(number);
            }
            let _ = self.browser(view, &format!("close {number}"));
        }
        view.request_frame();
    }

    /// Brings back what was closed last, as it was, with all that the same
    /// press closed, and offers what was closed before it: whether there was
    /// anything to bring back.
    pub(super) fn undo_close(&mut self, view: View) -> bool {
        let Some(last) = self.closings.held.pop() else { return false };
        let press = last.press;
        let mut back = vec![last];
        while let Some(held) = self.closings.held.pop_if(|held| press != 0 && held.press == press) {
            back.push(held);
        }
        self.offer_last(view);
        for held in &mut back {
            // What was written in one that ended by itself meanwhile stays in
            // the drafts.
            let bar = self.bar_of(&held.route);
            held.written.retain(|written| bar.as_ref().is_some_and(|bar| bar.closes(written.terminal())));
            talk::take_back(&mut held.written);
            self.show_closed(view, held);
        }
        if let Some(held) = back.into_iter().find(|held| held.stood.front.is_some())
            && let Some(front) = held.stood.front
        {
            self.visit_terminal(view, &held.route, front);
            if self.bar_of(&held.route).is_some_and(|bar| bar.zoom_again(held.stood)) {
                self.show(view);
            }
        }
        view.request_frame();
        true
    }

    /// Shows in the strip again what was closed here, where it was.
    fn show_closed(&mut self, view: View, held: &Held) {
        let Some(bar) = self.bar_of(&held.route) else { return };
        match &held.what {
            What::Terminals { ids, .. } => {
                bar.show_again(ids);
                self.show_list_of(view, &held.route);
                if self.connection.same(&held.route) {
                    self.show(view);
                }
            }
            What::Page { number, hushed } => {
                let Some(key) = bar.page_again(*number) else { return };
                if *hushed {
                    let _ = self.browser(view, &format!("perform {number} unmute"));
                }
                self.paint_pages(view);
                if self.connection.same(&held.route) {
                    self.page_placed(view, *number, key, false);
                }
            }
        }
    }

    /// What was closed did not end: it is in the strip again, and that is
    /// said. With no reason its computer is out of reach, and may have ended
    /// it all the same: what was written there stays in the drafts too.
    fn not_closed(&mut self, view: View, held: &mut Held, reason: Option<&str>) {
        self.talks.give_back(&held.route, &mut held.written, reason.is_some());
        self.show_closed(view, held);
        self.toast_failed(view, match reason {
            Some(reason) => format!("“{}” was not closed: {reason}", held.name),
            None => format!("“{}” was not closed.", held.name),
        });
    }

    /// Ends what was closed: its line went, or the window quits.
    pub(super) fn end_held(&mut self, view: View) {
        for held in std::mem::take(&mut self.closings.held) {
            self.withdraw_undo();
            self.end(view, held);
        }
    }

    fn end(&mut self, view: View, mut held: Held) {
        let here = self.connection.same(&held.route);
        match &mut held.what {
            // That is there again if nobody could be told.
            What::Page { number, .. } if let Some(there) = number_there(*number) => {
                shown::close(held.route.name(), there);
                if let Some(bar) = self.bar_of(&held.route) {
                    bar.browsers.gone(*number);
                }
            }
            What::Page { number, .. } => {
                let _ = self.browser(view, &format!("close {number}"));
                if here {
                    self.closings.leaving.push((*number, Instant::now()));
                    view.waker().wake_after(PAGE_GOES + Duration::from_millis(5));
                } else if let Some(bar) = self.fleet.bar_mut(&held.route) {
                    // There is nobody to ask while its computer is out of
                    // sight: it does not come back.
                    bar.browsers.gone(*number);
                }
            }
            What::Terminals { requests, .. } => {
                let to = if here { Some(self.requests.clone()) } else { self.fleet.requests(&held.route) };
                let Some(to) = to.filter(|_| !held.route.stale()) else { return self.not_closed(view, &mut held, None) };
                let (answer, answers) = mpsc::channel();
                let left = requests.len();
                for request in requests.drain(..) {
                    let _ = to.send((request, Some(Asker::Reply(answer.clone()))));
                }
                self.talks.forget_written(&held.route, &mut held.written);
                self.closings.ending.push(Ending { held, left, answers });
            }
        }
    }

    /// A page out of sight went by itself, and nothing brings it back as it
    /// was: whether it was one.
    pub(super) fn hidden_gone(&mut self, view: View, number: u32) -> bool {
        if !self.bar.as_mut().is_some_and(|bar| bar.browsers.gone(number)) {
            return false;
        }
        if let Some(at) = self.closings.held.iter().position(|held| matches!(held.what, What::Page { number: page, .. } if page == number)) {
            self.let_go_of(view, at);
        }
        true
    }

    /// Ends what was closed once its line is gone, and hears how that went.
    pub(super) fn tend_closing(&mut self, view: View) {
        if let Some(asked) = &mut self.closings.asked {
            let over = Instant::now() >= asked.until;
            asked.pages.iter_mut().for_each(|page| page.hear(over));
            if let Some(asked) = self.closings.asked.take_if(|asked| asked.pages.iter().all(|page| page.asks.is_some())) {
                self.leave_sites(view, asked.pages);
            }
        }
        if !self.closings.held.is_empty() && !self.undo_stands() {
            self.end_held(view);
        }
        let mut at = 0;
        while let Some((route, ids)) = self.closings.held.get(at).map(|held| (held.route.clone(), held.what.terminals().to_vec())) {
            match self.bar_of(&route).map(|bar| ids.is_empty() || ids.iter().any(|&id| bar.closes(id))) {
                Some(true) => at += 1,
                // It ended by itself, or was closed on another screen: there
                // is nothing to bring back.
                Some(false) => {
                    let mut held = self.let_go_of(view, at);
                    self.talks.forget_written(&route, &mut held.written);
                }
                // Its computer was left, or reached anew: what is open there
                // is told anew too.
                None => {
                    let mut held = self.let_go_of(view, at);
                    self.not_closed(view, &mut held, None);
                }
            }
        }
        self.hear_endings(view);
        self.pages_left(view);
    }

    /// Takes one out of what can be brought back: its line goes with it.
    fn let_go_of(&mut self, view: View, at: usize) -> Held {
        let held = self.closings.held.remove(at);
        if at == self.closings.held.len() {
            self.offer_last(view);
        }
        held
    }

    /// Whether what was closed has ended, for its computer too: until then it
    /// would count it among what is open.
    pub(super) fn closings_over(&self) -> bool {
        self.closings.held.is_empty() && self.closings.ending.is_empty()
    }

    fn hear_endings(&mut self, view: View) {
        if self.closings.ending.is_empty() {
            return;
        }
        let mut at = 0;
        while let Some(ending) = self.closings.ending.get_mut(at) {
            match ending.ended() {
                None => at += 1,
                Some(Ok(())) => {
                    self.closings.ending.remove(at);
                }
                Some(Err(reason)) => {
                    let mut ending = self.closings.ending.remove(at);
                    self.not_closed(view, &mut ending.held, reason.as_deref());
                }
            }
        }
        // What waited for that goes on.
        if self.closings.ending.is_empty() {
            view.waker().wake();
        }
    }

    /// A page told to go that is still there has its site ask: it is shown
    /// again, with the question.
    fn pages_left(&mut self, view: View) {
        if self.closings.leaving.is_empty() {
            return;
        }
        let Some(bar) = &mut self.bar else { return };
        self.closings.leaving.retain(|(number, _)| bar.browsers.hides(*number));
        let stays = self.closings.leaving.extract_if(.., |(_, since)| since.elapsed() >= PAGE_GOES).map(|(number, _)| number).collect::<Vec<_>>();
        for number in stays {
            if let Some(key) = self.bar.as_mut().and_then(|bar| bar.page_again(number)) {
                self.page_placed(view, number, key, true);
            }
        }
    }

    /// As the window quits: what was closed is ended now, and its computers
    /// have a moment to say that it is.
    pub(super) fn end_closings(&mut self, view: View) {
        self.end_held(view);
        let until = Instant::now() + LAST_WORD;
        for ending in self.closings.ending.drain(..) {
            for _ in 0..ending.left {
                if ending.answers.recv_timeout(until.saturating_duration_since(Instant::now())).is_err() {
                    break;
                }
            }
        }
    }

    /// Whether something closed can still be brought back: a window that
    /// opens itself anew waits for that.
    pub(super) fn holds_a_close(&self) -> bool {
        !self.closings.held.is_empty()
    }
}

/// Why a Terminal could not be ended: one that is gone already is.
fn refused(request: &Request, reply: &Reply) -> Option<String> {
    let (Reply::Failed { reason }, Request::Close { id, .. } | Request::CloseWith { id, .. }) = (reply, request) else { return None };
    (*reason != format!("no terminal {id}")).then(|| reason.clone())
}

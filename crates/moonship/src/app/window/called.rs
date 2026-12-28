//! What a conversation is called is its own: a name given to its tab or its row
//! is given to the conversation too, which keeps it once the tab is closed, in
//! its agent's own list as well. One made of what was said there is written by
//! an agent for whoever asks for it in the menu of the row, and is changed back
//! with a press.
use super::*;
use super::menu::{Menu, Offer};
use crate::app::icons::Icon;
use crate::app::talk::once::Once;
use crate::app::text_field::visible;
use crate::chat::js::J;
use crate::rows::Row;

/// The commands of the lines that say what is written: Stop, then Undo.
const STOP: isize = 1 << 24;
const UNDO: isize = STOP + 1000;
/// How long a conversation may take to be given its name.
const TAKES: Duration = Duration::from_secs(20);
/// After that it is given it again, so many times: words stood unsent at the
/// prompt of its agent, or it slept.
const AGAIN: Duration = Duration::from_secs(30);
const TRIES: u32 = 10;
/// How long its Terminal may take to say the name that it was given.
const SAYS: Duration = Duration::from_secs(60);
/// And how long an agent may think about one, a little longer than its
/// computer lets it.
const WRITES: Duration = Duration::from_secs(170);

/// A name on its way to its conversation.
struct Given {
    route: Connection,
    terminal: u32,
    name: String,
    asks: Option<Once>,
    next: Instant,
    tries: u32,
    /// It has it since then: the name of its Terminal gives way to it.
    taken: Option<Instant>,
}

/// One that an agent writes.
struct Written {
    route: Connection,
    terminal: u32,
    asks: Once,
    toast: u32,
    number: isize,
}

#[derive(Default)]
pub(super) struct Called {
    given: Vec<Given>,
    written: Vec<Written>,
    /// What the last one took the place of.
    before: Option<(Connection, u32, String, isize)>,
    count: isize,
}

impl Viewer {
    /// The conversation in a Terminal is called `name` from now on, where one
    /// goes on there and its computer can tell it: its row says it already.
    pub(super) fn call(&mut self, view: View, route: &Connection, terminal: u32, name: &str) {
        self.stop_writing(view, |of, id| of.same(route) && id == terminal);
        self.called.given.retain(|given| !(given.terminal == terminal && given.route.same(route)));
        let name = name.trim();
        if name.is_empty() || self.bar_at(route).and_then(|bar| bar.asked_of(terminal)).is_none() {
            return;
        }
        self.called.given.push(Given { route: route.clone(), terminal, name: name.to_owned(), asks: None, next: Instant::now(), tries: 0, taken: None });
        self.tend_called(view);
    }

    /// Has an agent write a name of what was said in a conversation.
    pub(super) fn call_anew(&mut self, view: View, computer: &str, terminal: u32) {
        let Some(route) = self.route_of(computer) else { return };
        if self.called.written.iter().any(|one| one.terminal == terminal && one.route.same(&route)) {
            return;
        }
        let Some((follow, name)) = self.bar_at(&route).and_then(|bar| Some((bar.asked_of(terminal)?, bar.name(terminal).into_owned()))) else { return };
        let mut asks = J::obj().with("do", "name").with("anew", true);
        if !self.settings.chat_names.trim().is_empty() {
            asks.set("how", self.settings.chat_names.trim());
        }
        self.called.count = (self.called.count + 1) % 1000;
        let number = self.called.count;
        let toast = self.toast_meanwhile(view, Some(Icon::Pencil), format!("Writing a name for “{}”…", short(&visible(&name))));
        self.toast_leads("Stop", STOP + number);
        self.called.written.push(Written { asks: Once::ask(view, &route, terminal, follow, asks, WRITES), route, terminal, toast, number });
    }

    /// Those of these conversations are not waited for any more.
    fn stop_writing(&mut self, view: View, of: impl Fn(&Connection, u32) -> bool) {
        for one in self.called.written.extract_if(.., |one| of(&one.route, one.terminal)).collect::<Vec<_>>() {
            self.meanwhile_over(one.toast);
            view.request_frame();
        }
    }

    /// The button of such a line. Whether it was one.
    pub(super) fn called_command(&mut self, view: View, command: isize) -> bool {
        if (STOP..STOP + 1000).contains(&command) {
            let whose: Vec<(Connection, u32)> = self.called.written.iter().filter(|one| STOP + one.number == command).map(|one| (one.route.clone(), one.terminal)).collect();
            self.stop_writing(view, |route, id| whose.iter().any(|(of, at)| *at == id && of.same(route)));
            return true;
        }
        if !(UNDO..UNDO + 1000).contains(&command) {
            return false;
        }
        if let Some((route, terminal, name, _)) = self.called.before.take_if(|(.., number)| UNDO + *number == command) {
            self.name_terminal(view, &route, terminal, name);
        }
        true
    }

    /// Takes in what the conversations said to their names, and what was
    /// written.
    pub(super) fn tend_called(&mut self, view: View) {
        if self.called.given.is_empty() && self.called.written.is_empty() {
            return;
        }
        let now = Instant::now();
        for mut one in std::mem::take(&mut self.called.given) {
            if self.gives(view, &mut one, now) {
                self.called.given.push(one);
            }
        }
        let mut over = Vec::new();
        self.called.written.retain_mut(|one| {
            let result = one.asks.over(now);
            result.is_none() || { over.push((one.route.clone(), one.terminal, one.toast, one.number, result)); false }
        });
        for (route, terminal, toast, number, result) in over {
            self.meanwhile_over(toast);
            // Its tab was closed meanwhile.
            let Some(was) = self.bar_at(&route).filter(|bar| bar.has_terminal(terminal)).map(|bar| bar.name(terminal).into_owned()) else { continue };
            match result.unwrap_or_else(|| Err(String::new())).map(|line| line.str("name").unwrap_or_default().trim().to_owned()) {
                Ok(name) if !name.is_empty() => {
                    self.name_terminal(view, &route, terminal, name.clone());
                    let undo = (name != was).then_some(("Undo", UNDO + number));
                    self.toast(view, Some(Icon::Pencil), format!("Named “{}”", short(&visible(&name))), undo);
                    self.called.before = undo.map(|_| (route, terminal, was, number));
                }
                Ok(_) => self.toast_failed(view, format!("“{}” has no new name: the agent wrote none.", short(&visible(&was)))),
                Err(why) => self.toast_failed(view, format!("“{}” has no new name. {why}", short(&visible(&was)))),
            }
        }
        view.request_frame();
    }

    /// Goes on with one that is given; whether there is more to do.
    fn gives(&mut self, view: View, one: &mut Given, now: Instant) -> bool {
        let Some(bar) = self.bar_at(&one.route) else { return false };
        // Named otherwise since, or closed.
        let Some(facts) = bar.terminal_facts(one.terminal).filter(|_| bar.has_terminal(one.terminal)) else { return false };
        if let Some(since) = one.taken {
            // The conversation says it itself now, so that a name it is given
            // elsewhere is seen here too.
            if facts.name == one.name && bar.untitled(one.terminal) == one.name {
                if let Some(to) = self.requests_to(&one.route) {
                    let _ = to.send((Request::Rename { id: one.terminal, name: String::new() }, None));
                }
                return false;
            }
            return !facts.name.is_empty() && now.saturating_duration_since(since) < SAYS;
        }
        if let Some(asks) = &mut one.asks {
            match asks.over(now) {
                None => return true,
                Some(Ok(_)) => {
                    (one.asks, one.taken) = (None, Some(now));
                    view.waker().wake_after(Duration::from_millis(100));
                    return true;
                }
                Some(Err(_)) => {
                    one.tries += 1;
                    (one.asks, one.next) = (None, now + AGAIN);
                    view.waker().wake_after(AGAIN + Duration::from_millis(10));
                }
            }
        }
        if one.tries >= TRIES {
            return false;
        }
        let Some(follow) = bar.asked_of(one.terminal) else { return false };
        if now >= one.next && !bar.sleeps(one.terminal) {
            one.asks = Some(Once::ask(view, &one.route, one.terminal, follow, J::obj().with("do", "name").with("text", one.name.as_str()), TAKES));
        }
        true
    }

    /// In the menu of a conversation, under Rename: a name made of what was
    /// said in it. Not where its chat says that it has none to make.
    pub(super) fn anew_item(&self, menu: &mut Menu, computer: &str, row: &Row) {
        let one = match row {
            Row::Terminal(id) => Some(*id),
            row => self.bar.as_ref().and_then(|bar| bar.conversation_of(computer, row)),
        };
        let Some(terminal) = one else { return };
        if self.list_named(computer).and_then(|bar| bar.asked_of(terminal)).is_none() {
            return;
        }
        let Some(route) = self.route_of(computer) else { return };
        if self.talks.can_not(&route, terminal, "name") {
            return;
        }
        self.far_item(menu, computer, "Name It from What Was Said", Offer::CallAnew(computer.to_owned(), terminal));
    }
}

/// A name for a line that says something about it.
fn short(name: &str) -> String {
    const MOST: usize = 40;
    if name.chars().count() <= MOST { name.to_owned() } else { format!("{}…", name.chars().take(MOST - 1).collect::<String>().trim_end()) }
}

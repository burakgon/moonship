//! The bell: what every connected computer told, in one list, the newest
//! first (0.47). Each computer keeps its own and what was read of it. A row
//! of another than this one says which, and a press on it goes there. What
//! comes new calls the person, whichever computer told it.
use super::*;

impl Tidying {
    /// The notices of each computer, those of the one in front first.
    pub(super) fn lists(&self) -> impl Iterator<Item = &Notices> {
        std::iter::once(&self.notices).chain(&self.elsewhere)
    }

    /// What stands in the list, each with its computer: as many as one
    /// computer keeps.
    fn news(&self) -> Vec<(&str, &Read)> {
        let mut news: Vec<_> = self.lists().flat_map(|of| of.list.iter().map(|n| (&*of.computer, n))).collect();
        news.sort_by_key(|(_, n)| std::cmp::Reverse(n.at));
        news.truncate(crate::notifications::MOST);
        news
    }

    fn unread(&self) -> bool {
        self.lists().any(|of| of.unread > 0)
    }

    /// The button at the list's head.
    fn head(&self) -> Option<&'static str> {
        self.unread().then_some("Mark All Read")
    }
}

impl Viewer {
    pub(super) fn toggle_bell(&mut self, view: View) {
        if self.tidying.bell.take().is_some() {
            view.request_frame();
            return;
        }
        self.tidying.archived = None;
        let anchor = self.bar.as_ref().and_then(|bar| bar.bell_button());
        let mut bell = Floating::new(anchor, "Notifications", ("No notifications yet", "What an agent finishes, asks or fails at is listed here, newest first."));
        bell.head = self.tidying.head();
        bell.gear = true;
        self.tidying.bell = Some(bell);
        self.tidying.notices.again();
        self.tidying.elsewhere.iter_mut().for_each(Notices::again);
        view.request_frame();
    }

    /// Whether the bell's list is open.
    pub(in crate::app::window) fn bell_open(&self) -> bool {
        self.tidying.bell.is_some()
    }

    pub(in crate::app::window) fn close_bell(&mut self, view: View) {
        self.tidying.bell = None;
        view.request_frame();
    }

    /// The list's rows, as they are drawn and pressed.
    fn bell_lines(&self) -> Vec<Line> {
        let rows = self.tidying.news().into_iter().map(|(computer, n)| (n, known(self.list_named(computer), n), elsewhere(computer)));
        tidy::bell_lines(rows, &self.theme)
    }

    /// Whose news the list has: the one computer, or how many.
    fn bell_of(&self) -> String {
        match self.tidying.lists().count() {
            1 => self.computer_title(),
            several => format!("{several} computers"),
        }
    }

    /// An event for the list: whether it took it, and nothing where it left
    /// it to what is under it, or is not open.
    pub(super) fn bell_input(&mut self, view: View, event: &Event, above: i32) -> Option<bool> {
        self.tidying.bell.as_ref()?;
        let lines = self.bell_lines();
        let outcome = self.tidying.bell.as_mut()?.input(event, &lines, self.size, self.glyphs.scale, above, view);
        let news = |tidying: &Tidying, at: usize| tidying.news().get(at).map(|(computer, n)| ((*computer).to_owned(), (*n).clone()));
        match outcome {
            Outcome::Stay => return Some(matches!(event, Event::Mouse(_) | Event::Scroll(_))),
            Outcome::Through => return None,
            Outcome::Close => self.tidying.bell = None,
            Outcome::Head => drop(self.tidy_action(view, Action::ReadAll)),
            Outcome::Gear => self.open_rings(view),
            Outcome::Row(at) | Outcome::First(at) | Outcome::Other(at) => {
                if let Some((computer, notice)) = news(&self.tidying, at) {
                    self.tidying.bell = None;
                    self.press_news(view, &computer, notice);
                }
            }
            Outcome::Menu(at) => {
                if let Some((computer, notice)) = news(&self.tidying, at) {
                    let mut menu = Menu::new();
                    menu.add(if notice.read { "Mark as Unread" } else { "Mark as Read" }, Offer::List(Action::Read { computer, number: notice.number, read: !notice.read }));
                    if self.tidying.unread() {
                        menu.add("Mark All Read", Offer::List(Action::ReadAll));
                    }
                    self.offer_at(view, menu, None);
                }
            }
        }
        view.request_frame();
        Some(true)
    }

    /// A press on a row, which the window does that has what it tells of.
    fn press_news(&mut self, view: View, computer: &str, notice: Read) {
        if let Some(there) = self.window_told(computer, &notice) {
            let of = computer.to_owned();
            return self.lead(view, there, computer, move |there, view| there.press_news(view, &of, notice));
        }
        // Its page, if it has one on the web, opens as every link. All else
        // is on its computer.
        let web = web_link(&notice.link);
        if (!web || crate::app::pull_marks::at(&notice.link).is_some()) && self.told_once_there(view, computer, &notice) {
            return;
        }
        let front = computer == self.connection.name();
        if !front {
            self.leave_front(view);
        }
        if !((front || self.go_to(view, computer)) && self.go_to_notice(view, &notice)) && web {
            self.open_link(view, None, &notice.link);
        }
    }

    /// What every computer that answers told since, taken in: those of the
    /// one in front here, and of each other.
    pub(super) fn tend_bell(&mut self, view: View) {
        self.tidying.comes_in_front(self.connection.name());
        for route in self.followed() {
            let Some((revision, snoozed)) = self.bar_at(&route).map(|bar| (bar.notices().0, bar.snoozed())) else { continue };
            let notices = self.tidying.notices_of(route.name());
            // Taken in before they are asked for again: what was posted while
            // an answer was on its way is asked for as that comes, for nothing
            // else may wake the window for it.
            let came = notices.take();
            notices.tend(&route, revision, &view.waker());
            let woken = notices.woken(snoozed, crate::core::seconds());
            self.ring_woken(&route, &woken);
            if let Some(ring) = came {
                self.notices_came(view, &route, &ring);
            }
        }
        // One that does not answer for a while keeps its news in the list,
        // and what comes to them meanwhile rings as it is back. One that was
        // disconnected or removed takes them along.
        let (fleet, elsewhere) = (&self.fleet, &mut self.tidying.elsewhere);
        elsewhere.retain(|of| of.computer == "local" || fleet.connected(&of.computer) == Some(true));
        let unread = |name: &str| elsewhere.iter().any(|of| of.computer == name);
        let count = fleet.every_bar().filter(|(name, ..)| unread(name)).map(|(_, _, bar, _)| bar.news()).fold(0, u32::saturating_add);
        if let Some(bar) = &mut self.bar
            && std::mem::replace(&mut bar.news_elsewhere, count) != count
        {
            view.request_frame();
        }
        // The list goes with the Sidebar it stands on.
        if self.bar.is_none() {
            self.tidying.bell = None;
        }
    }

    /// The computers whose news the bell lists, and which call the person, as
    /// do questions that were snoozed there: every one that answers.
    fn followed(&self) -> Vec<Connection> {
        let others = self.fleet.every_bar().filter(|(.., answers)| *answers).map(|(_, route, ..)| route.clone());
        std::iter::once(self.connection.clone()).chain(others).collect()
    }

    /// A computer told its notifications: what is new of them rings, and the
    /// bell counts and lists them.
    fn notices_came(&mut self, view: View, route: &Connection, ring: &[Read]) {
        let notices = self.tidying.notices_of(route.name());
        // The kinds the Sidebar's count leaves out, as this list has them.
        let more = notices.list.iter().filter(|n| !n.read && !crate::notifications::FIRST_KINDS.contains(&n.kind)).count();
        if let Some(bar) = self.bar_of(route) {
            bar.notices_more = u32::try_from(more).unwrap_or(u32::MAX);
        }
        let head = self.tidying.head();
        if let Some(bell) = &mut self.tidying.bell {
            bell.head = head;
        }
        // Drawn anew only when an answer came: never a frame for nothing.
        if self.bell_open() || self.connection.same(route) {
            view.request_frame();
        }
        self.ring_notices(route, ring);
    }

    pub(super) fn draw_bell(&self, above: i32, over: &mut Vec<Mark<'_>>) {
        let Some(mut bell) = self.tidying.bell.as_ref() else { return };
        let (lines, front) = (self.bell_lines(), &self.tidying.notices);
        // Where there is nothing yet, by the computer in front.
        let failed = if front.loaded { None } else { front.failed.as_deref() };
        let loading;
        if lines.is_empty() && !front.loaded && failed.is_none() {
            loading = Floating::new(bell.anchor, bell.title, ("Loading…", "Asking this computer for its notifications."));
            bell = &loading;
        }
        bell.draw(&lines, &self.bell_of(), failed, self.size, self.glyphs.scale, above, &self.theme, over);
    }

    pub(super) fn describe_bell(&self, above: i32) -> String {
        self.tidying.bell.as_ref().map(|bell| bell.describe("bell", &self.bell_lines(), self.size, self.glyphs.scale, above)).unwrap_or_default()
    }
}

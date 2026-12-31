//! The browser's pages in the window: how one opens and where it goes, what
//! the browser tells of them, and the menu of one. The browser itself is
//! native; it is told what to do in words, a page by its number.
//!
//! With `--control` and no browser, a stand-in asked for by `page on` keeps
//! pages as words, so that the window's part can be tested without Chromium.
//! With one, `page elsewhere` has another window for its pages, for tests of
//! a page that goes from window to window.
use super::*;
use super::browser_more::{Do, news};
use super::menu::{COMMAND, Menu, Offer, SHIFTED};
use super::previews::Open;
use crate::app::browser_pane::number_there;
use crate::app::browser_profiles::{PRIVATE, computer_of, there};
use crate::app::icons::Icon;
use crate::app::shown;
use crate::app::sidebar::{Opening, Tab};
use std::cell::RefCell;
use std::collections::VecDeque;

/// What leads to the browser's settings: its profiles, their sign-ins and who
/// may use them.
const SETTINGS: &str = "Browser Settings…";

/// A page's toolbar is of the card it lies in, light or dark as the theme is,
/// and so is the system for its site where nobody chose otherwise. Said to the
/// browser before its first page, which knows it from its first line on then.
pub(super) fn paints(theme: &Theme) -> String {
    let [r, g, b] = theme.background;
    format!("color {r} {g} {b} {}", if theme.is_dark() { "dark" } else { "light" })
}

/// What the browser tells of a page, as `browser/Page.h` numbers it.
pub(super) mod told {
    /// It opened a page of its own: an agent's, or one a page opened.
    pub const OPENED: u32 = 1;
    pub const TITLE: u32 = 2;
    pub const CLOSED: u32 = 3;
    /// It was pressed in, or typed in: it is in front.
    pub const PRESSED: u32 = 4;
    /// Who works with it changed, or whether it is recorded.
    pub const ACTIVITY: u32 = 5;
    /// An agent asked to see it.
    pub const SHOW: u32 = 6;
    /// ⌘T in it: another page.
    pub const NEW: u32 = 7;
    /// A press on the window left it key while the page is in front.
    pub const RECONCILE: u32 = 8;
    /// ⌘W in it. Those between are of `browser_more`.
    pub const CLOSE: u32 = 12;
}

impl Viewer {
    /// Whether pages of the computer in front can be opened here.
    pub(super) fn has_browser(&self) -> bool {
        self.has_browser_of(&self.connection)
    }

    /// Whether this window has Chromium, whichever computer is in front.
    pub(super) fn browser_there(&self) -> bool {
        desktop::browser::available() || stand_in(|browser| browser.on)
    }

    /// Tells the browser what to do.
    pub(super) fn browser(&mut self, view: View, words: &str) -> Result<String, String> {
        if !desktop::browser::available() && stand_in(|browser| browser.on) {
            return Ok(stand_in(|browser| browser.ask(view, words)));
        }
        view.browser(words)
    }

    /// Has a page of another window here from now on, or one that closed
    /// there a moment ago.
    pub(super) fn take_page(&mut self, view: View, number: u32) {
        let _ = self.browser(view, &format!("take {number}"));
    }

    /// Opens a page, or a new one where `url` is none: where it goes as it
    /// was asked for, in front if it comes there. From a page it opens in the
    /// profile of that one.
    pub(super) fn open_page(&mut self, view: View, opener: u32, url: Option<&str>, opening: Opening) -> Result<u32, String> {
        let bar = self.bar.as_ref();
        let from = bar.and_then(|bar| bar.browsers.opener(opener)).unwrap_or(opener);
        let of_page = bar.and_then(|bar| bar.browsers.state(opener)).map(|state| state.profile.clone()).filter(|profile| !profile.is_empty());
        let profile = of_page.unwrap_or_else(|| self.opens_here(from));
        let words = self.opens_page_in(view, &profile, from, url)?;
        let number = self.browser(view, &words)?.trim().parse::<u32>().map_err(|_| String::from("The browser did not open the page."))?;
        // One that comes by itself waits behind new work that is written.
        if opening != Opening::Agent {
            self.page_gives_way(view);
        }
        self.place_page(view, number, opener, opening);
        Ok(number)
    }

    /// The page an agent of the computer in front worked with, by the number it
    /// knows it by, comes in front (0.53).
    pub(super) fn show_page_of(&mut self, view: View, number: u32) {
        let number = shown::known_as(self.connection.name(), number).unwrap_or(number);
        match self.bar.as_ref().and_then(|bar| bar.browsers.key(number)) {
            Some(key) => self.select(view, key, true),
            None => self.toast(view, Some(Icon::Browser), "That page is closed, or in another window.", None),
        }
    }

    pub(super) fn paint_pages(&mut self, view: View) {
        let _ = self.browser(view, &paints(&self.theme));
    }

    pub(super) fn place_page(&mut self, view: View, number: u32, opener: u32, opening: Opening) {
        self.paint_pages(view);
        let Some(bar) = &mut self.bar else { return };
        let (key, front) = bar.open_page(number, opener, opening);
        self.page_placed(view, number, key, front);
    }

    /// A page has its place: its title, and in front if it comes there.
    pub(super) fn page_placed(&mut self, view: View, number: u32, key: u32, front: bool) {
        self.read_title(view, number);
        self.ask_page_state(view, number);
        if front {
            self.comes_in_front(view, key);
        } else {
            self.place();
        }
        view.request_frame();
    }

    /// Takes in what a page is called, the picture its site has for its tab,
    /// and the port of the development server it is of, which tells the pages
    /// of two workspaces apart.
    pub(super) fn read_title(&mut self, view: View, number: u32) {
        // What another window shows its computer tells.
        if number_there(number).is_some() {
            return;
        }
        let Ok(title) = self.browser(view, &format!("title {number}")) else { return };
        let address = self.browser(view, &format!("address {number}")).unwrap_or_default();
        let icon = self.browser(view, &format!("icon {number}")).unwrap_or_default();
        let here = self.browser_with(view, number) == "local";
        let port = self.server_port(&address, here);
        if let Some(bar) = self.page_bar(number) {
            bar.browsers.set_title(number, &title, port);
            bar.browsers.set_address(number, &address);
            bar.browsers.set_icon(number, &icon);
        }
    }

    /// Takes in who works with a page, and whether it is recorded.
    fn read_activity(&mut self, view: View, number: u32) {
        let words = self.browser(view, &format!("activity {number}")).unwrap_or_default();
        let mut words = words.split(' ');
        let recording = words.next() == Some("1");
        let agents = words.filter_map(|id| id.parse().ok()).collect();
        let (size, scale) = (self.size, self.glyphs.scale);
        if let Some(bar) = self.page_bar(number)
            && bar.browsers.set_activity(number, agents, recording)
        {
            bar.lay_out(size, scale);
            view.request_frame();
        }
    }

    /// A page, or what was beside one, comes in front without a press: while
    /// new work is written it does so behind that, and takes no keys.
    fn comes_in_front(&mut self, view: View, key: u32) {
        let keys = !self.starting.writing();
        self.select(view, key, keys);
    }

    /// What the browser told of a page of `computer` while another one is in
    /// front. The list of that one takes it in all the same, and nothing comes
    /// in front: a page that an agent opens has its place at once, and goes
    /// wherever its workspace goes meanwhile.
    pub(super) fn page_told_meanwhile(&mut self, view: View, computer: &str, number: u32, what: u32) {
        match (self.page_bar(number), what) {
            (None, told::CLOSED) => self.fleet.page_gone(number),
            (Some(bar), told::CLOSED) => {
                if !bar.browsers.gone(number)
                    && let Some(was) = bar.browsers.close(number)
                {
                    bar.browsers.remember(was);
                }
            }
            (None, _) => {
                // One closed a moment ago may tell something yet.
                if self.goes_to_its_agent(view, number) || what != told::OPENED {
                    return;
                }
                let Some((opener, opening)) = self.opened_by(view, number) else { return };
                self.paint_pages(view);
                let (size, scale) = (self.size, self.glyphs.scale);
                if let Some(bar) = self.route_of(computer).and_then(|route| self.bar_of(&route)) {
                    // The window may have another size since this computer
                    // was in front, and a list that never was has none.
                    bar.lay_out(size, scale);
                    bar.open_page(number, opener, opening);
                    bar.sync_browser_agents(view, computer);
                }
                self.read_title(view, number);
                self.ask_page_state(view, number);
            }
            (Some(_), what) => match what {
                told::TITLE => self.read_title(view, number),
                told::ACTIVITY => self.read_activity(view, number),
                news::STATE => self.ask_page_state(view, number),
                _ => {}
            },
        }
    }

    /// Has the page that an agent opened go to the other window that has the
    /// agent: the browser tells of each new one here first. Whether there is
    /// such a window.
    fn goes_to_its_agent(&mut self, view: View, number: u32) -> bool {
        let origin = self.browser(view, &format!("origin {number}")).unwrap_or_default();
        let there = match origin.split(' ').collect::<Vec<_>>()[..] {
            ["agent" | "agent-background", terminal] => {
                let computer = self.browser_with(view, number);
                terminal.parse().ok().and_then(|id| self.window_of_agent(view, &computer, id))
            }
            _ => None,
        };
        there.is_some_and(|there| windows::tell(there, windows::Word::Page(number)).is_ok())
    }

    /// What opened a page that came by itself, an agent or another page, and
    /// so where it goes.
    fn opened_by(&mut self, view: View, number: u32) -> Option<(u32, Opening)> {
        let origin = self.browser(view, &format!("origin {number}")).unwrap_or_default();
        match origin.split(' ').collect::<Vec<_>>()[..] {
            ["agent" | "agent-background", terminal] => Some((terminal.parse().unwrap_or(0), Opening::Agent)),
            ["page", page] => {
                let page = page.parse().ok()?;
                let from = self.page_bar(page)?.browsers.key(page)?;
                Some((from, Opening::After(from)))
            }
            _ => None,
        }
    }

    /// What the browser told of a page.
    pub(super) fn page_told(&mut self, view: View, number: u32, what: u32) {
        if what == told::PRESSED {
            self.tell_used();
        }
        if self.browser_news(view, number, what) {
            return;
        }
        let Some(bar) = &self.bar else { return };
        // One closed here is out of sight until it is gone or comes back.
        if what != told::CLOSED && bar.browsers.hides(number) {
            return;
        }
        let key = bar.browsers.key(number);
        match what {
            // One that no list took in as it opened comes as it tells
            // something next.
            _ if key.is_none() && what != told::CLOSED => {
                let here = bar.selection().unwrap_or(0);
                if self.goes_to_its_agent(view, number) {
                    return;
                }
                let (opener, opening) = self.opened_by(view, number).unwrap_or((here, Opening::Tab));
                self.place_page(view, number, opener, opening);
            }
            told::TITLE => {
                self.read_title(view, number);
                if let Some(bar) = &mut self.bar {
                    bar.lay_out(self.size, self.glyphs.scale);
                    view.request_frame();
                }
            }
            told::CLOSED => self.page_closed(view, number),
            told::PRESSED if let Some(key) = key && bar.browsers.active != Some(number) => self.select(view, key, false),
            told::ACTIVITY => self.read_activity(view, number),
            told::SHOW if let Some(key) = key => self.select(view, key, false),
            told::NEW if let Some(key) = key => {
                let _ = self.open_page(view, key, None, Opening::Tab);
            }
            told::CLOSE if let Some(key) = key => {
                self.close_page(view, key);
            }
            told::RECONCILE if bar.browsers.active == Some(number) => {
                let _ = self.browser(view, &format!("focus {number}"));
            }
            _ => {}
        }
    }

    /// The other window that has a Terminal of a computer, which an agent
    /// opens a page from.
    fn window_of_agent(&self, view: View, computer: &str, terminal: u32) -> Option<View> {
        let holds = self.list_named(computer)?.window_with(terminal)?;
        windows::with(computer, holds).filter(|there| *there != view)
    }

    /// A page closed. One closed here after its site asked is a press away,
    /// at its address: the browser remembers no private page, and none that
    /// had no address.
    fn page_closed(&mut self, view: View, number: u32) {
        if self.hidden_gone(view, number) {
            return;
        }
        let Some(bar) = &mut self.bar else { return };
        let Some(key) = bar.browsers.key(number) else { return };
        let asked = bar.browsers.closing.take_if(|closing| *closing == number).is_some();
        let words = super::closing::closed(&bar.name(key));
        self.pages_leave(view, &[number], false);
        if asked && self.closed_last(view) == Some(number) {
            // The offer is of the page closed last, and of no other.
            self.withdraw(Command::ReopenTab as isize);
            self.toast(view, Some(Icon::Browser), words, Some(("Reopen", Command::ReopenTab as isize)));
        }
    }

    /// Takes pages out of the browser, gone or only out of sight: the one after
    /// them comes in front, if one of them was. As the last one goes the browser
    /// goes with it, and the session is there again.
    pub(super) fn pages_leave(&mut self, view: View, numbers: &[u32], hide: bool) {
        let Some(bar) = &mut self.bar else { return };
        let leaving: Vec<u32> = numbers.iter().filter_map(|&number| bar.browsers.key(number)).collect();
        if leaving.is_empty() {
            return;
        }
        let front = bar.browsers.selection().filter(|key| leaving.contains(key));
        let shown = bar.browsers.slot.map(|slot| slot.key).filter(|key| leaving.contains(key));
        let next = front.or(shown).and_then(|key| bar.page_after(key, &leaving));
        for &number in numbers {
            if hide {
                bar.browsers.hide(number);
            } else if let Some(was) = bar.browsers.close(number) {
                bar.browsers.remember(was);
            }
        }
        bar.lay_out(self.size, self.glyphs.scale);
        if front.is_none() {
            if let Some(next) = next {
                bar.show_beside(next);
            }
            self.show(view);
        } else if let Some(id) = next.or_else(|| bar.focus()) {
            self.comes_in_front(view, id);
        } else {
            self.show(view);
        }
        view.request_frame();
    }

    /// The page that the browser of the computer in front would open again:
    /// its number as it was.
    fn closed_last(&mut self, view: View) -> Option<u32> {
        let words = format!("closed{}", self.of_browser());
        self.browser(view, &words).ok()?.trim().parse().ok()
    }

    /// What such a word ends in, where the computer in front is another one.
    fn of_browser(&self) -> String {
        if self.connection.remote() { format!(" @{}", self.connection.name()) } else { String::new() }
    }

    /// The browser's commands of the menu bar.
    pub(super) fn browser_command(&mut self, view: View, command: Command) {
        if !self.has_browser() {
            return self.does_not_fit(view, command);
        }
        let Some(bar) = &self.bar else { return };
        let here = bar.selection().unwrap_or(0);
        match command {
            // From the browser back to the session; else to the page used last
            // in it, or a new one.
            Command::Browser if bar.browser_in_front() => {
                if let Some(id) = bar.focus().filter(|&id| bar.in_one_strip(id, here)) {
                    self.look_at(view, id);
                }
            }
            Command::Browser if let Some(key) = bar.page_of_tab() => self.look_at(view, key),
            Command::Browser | Command::BrowserTab => {
                if let Err(reason) = self.open_page(view, here, None, Opening::Tab) {
                    eprintln!("moonship: {reason}");
                }
            }
            // What can still come back as it was is back by now: this is the
            // page closed before, at its address.
            Command::ReopenTab => {
                let from = bar.browsers.opener(here).unwrap_or(here);
                self.withdraw(Command::ReopenTab as isize);
                let Some(closed) = self.closed_last(view) else { return self.does_not_fit(view, command) };
                let was = self.bar.as_mut().and_then(|bar| bar.browsers.recall(closed));
                let from = was.as_ref().map_or(from, |was| was.opener);
                let words = format!("reopen {from}{}", self.of_browser());
                if let Ok(number) = self.browser(view, &words)
                    && let Ok(number) = number.trim().parse()
                {
                    match was.and_then(|was| self.bar.as_mut()?.page_back(number, &was)) {
                        Some(key) => {
                            self.paint_pages(view);
                            self.page_placed(view, number, key, true);
                        }
                        None => self.place_page(view, number, here, Opening::Tab),
                    }
                }
            }
            Command::MarkupBrowser => {
                if let Some(page) = bar.page_in_front() {
                    let _ = self.browser(view, &format!("perform {page} annotate"));
                }
            }
            _ => {}
        }
    }

    /// The browser fills the window with a page of it, or what stands around it
    /// comes back.
    pub(super) fn fill_window(&mut self, view: View, key: u32) {
        let Some(bar) = &self.bar else { return };
        if bar.fills() != Some(key) {
            // What lies over it goes, and a file beside it waits in its tab.
            self.leave_front(view);
            self.look_at(view, key);
            self.leave_document_in_its_tab();
            self.sync_document_tabs(view);
        }
        if self.bar.as_mut().is_some_and(|bar| bar.fill(key)) {
            self.show(view);
        }
    }

    /// The browser stands beside the session from now on, on `side` or where
    /// there is most room, or in its own tab again: in front either way.
    pub(super) fn stand_browser(&mut self, view: View, beside: bool, side: Option<Side>) {
        let Some(key) = self.bar.as_ref().and_then(Bar::page_of_tab) else { return };
        self.leave_front(view);
        if let Some(bar) = &mut self.bar {
            bar.stand_browser(beside, side);
        }
        self.look_at(view, key);
    }

    /// The list and the panel come back beside a page that filled the window.
    /// Whether one did.
    pub(super) fn unfill(&mut self, view: View) -> bool {
        let filled = self.bar.as_mut().is_some_and(Bar::unfill);
        if filled {
            self.show(view);
        }
        filled
    }

    /// A page fills the window since the last event, or does no more, as where
    /// another came in front: everything has its place anew.
    pub(super) fn tend_filled(&mut self, view: View) {
        let fills = self.bar.as_ref().is_some_and(|bar| bar.fills().is_some());
        if std::mem::replace(&mut self.filled, fills) == fills {
            return;
        }
        self.name_sidebar(view);
        self.place();
        view.request_frame();
    }

    /// Shows the page a workspace of this computer comes back to, if any.
    pub(super) fn resume_page(&mut self, view: View, computer: &str, workspace: &str) -> bool {
        let here = computer == self.connection.name() && !self.connection.stale();
        let Some(key) = self.bar.as_mut().filter(|_| here).and_then(|bar| bar.resume(workspace)) else { return false };
        self.look_at(view, key);
        true
    }

    /// The browser's tools and settings, for the page it shows: as the browser
    /// tells what holds of it now.
    pub(super) fn page_menu(&mut self, view: View, key: u32) -> bool {
        let mut menu = Menu::new();
        if !self.page_items(view, &mut menu, key) {
            return false;
        }
        // Its button is near the end of the head: the menu reaches back from
        // under it, and what opens beside a row opens before it.
        menu.end();
        let under = self.bar.as_ref().and_then(|bar| bar.button_rect(Button::PageMenu(key)));
        self.offer_at(view, menu, under);
        true
    }

    /// The rows of that menu, in groups; whether there are any.
    pub(super) fn page_items(&mut self, view: View, menu: &mut Menu, key: u32) -> bool {
        let Some(page) = self.bar.as_ref().and_then(|bar| bar.browsers.page(key)) else { return false };
        let state = self.browser(view, &format!("menu {page}")).unwrap_or_default();
        let holds = |word: &str| state.split(' ').any(|w| w == word);
        // What it does with the page as it is: point, mark up, record.
        // Where elements are pointed at one after another, that takes the
        // place of one alone.
        if self.browser_can(view, "elements") {
            self.pointing_items(menu, page, key);
        } else {
            menu.add(if holds("picking") { "Stop Pointing" } else { "Point at an Element" }, Offer::Page(page, "pick"));
        }
        if !holds("busy") {
            menu.command("Mark Up Screenshot…", Offer::Page(page, "annotate"), "m", SHIFTED);
        }
        if holds("draft") {
            menu.add("Review Capture…", Offer::Page(page, "review"));
        }
        if holds("recording") {
            menu.add("Stop Recording", Offer::Page(page, "record"));
        } else if !holds("busy") {
            menu.add("Record Page", Offer::Page(page, "record"));
        }
        if holds("shared") {
            menu.add("Stop Sharing Capture", Offer::Page(page, "unshare"));
        }
        menu.rule();
        // What finds in it, loads it again and plays it.
        self.browser_page_items(view, menu, page, key);
        menu.rule();
        // How it shows: its size, light or dark, and its profile, each a menu of
        // its own with what holds at its end, and its tools.
        let mut one_of = |title: &str, rows: [(&'static str, &'static str); 3]| {
            let (now, says) = rows.into_iter().find(|(word, _)| holds(word)).unwrap_or(rows[0]);
            let mut sub = Menu::new();
            for (word, title) in rows {
                sub.choose(title, word == now, Offer::Page(page, word));
            }
            menu.sub(title, sub);
            menu.key(says);
        };
        one_of("Size", [("fit", "Full Size"), ("phone", "Phone Size"), ("tablet", "Tablet Size")]);
        let followed = if cfg!(target_os = "linux") { "Same as the System" } else { "Same as Moonship" };
        one_of("Appearance", [("follow", followed), ("light", "Light Mode"), ("dark", "Dark Mode")]);
        self.profile_sub(view, menu, key);
        menu.command("Developer Tools", Offer::Page(page, "tools"), "i", COMMAND | modifiers::OPTION);
        if holds("web") {
            menu.add("Open in Default Browser", Offer::Page(page, "external"));
        }
        menu.rule();
        menu.add(SETTINGS, Offer::Command(Command::BrowserProfiles));
        true
    }

    /// The menu of the browser as a whole, of its tab and of the free room of
    /// its head.
    pub(super) fn browser_menu(&self) -> Menu {
        let mut menu = Menu::new();
        let Some(bar) = &self.bar else { return menu };
        let pages = bar.browser_pages();
        // Where other windows have all of them there is nothing to place yet.
        let elsewhere = pages.iter().all(|&key| bar.is_elsewhere(key));
        if elsewhere {
            for &key in &pages {
                menu.add(format!("Open “{}” Here", bar.name(key)), Offer::Tab(Tab::Panes(vec![key])));
            }
            menu.rule();
        }
        menu.add("New Page", Offer::Command(Command::BrowserTab));
        menu.rule();
        if !elsewhere {
            if bar.browser_beside() {
                menu.add("Show in Its Own Tab", Offer::Browser(Do::Stand(false)));
            } else if bar.can_stand_beside() {
                menu.add("Show Beside the Session", Offer::Browser(Do::Stand(true)));
            }
            menu.choose("Full Window", bar.fills().is_some(), Offer::Browser(Do::Fill));
            menu.key(&crate::app::shortcuts::label(Command::ZoomPane));
            menu.rule();
        }
        menu.add(SETTINGS, Offer::Command(Command::BrowserProfiles));
        menu.rule();
        menu.add("Close Browser", Offer::Browser(Do::Close));
        menu
    }

    /// The menu of a page's tab.
    pub(super) fn page_tab_menu(&self, key: u32) -> Menu {
        let mut menu = Menu::new();
        let Some(bar) = &self.bar else { return menu };
        let Some(page) = bar.browsers.page(key) else { return menu };
        if let Some(there) = bar.browsers.there(key) {
            menu.caption(&format!("Open on {}", there.window));
            menu.add("Open Here", Offer::Tab(Tab::Panes(vec![key])));
            menu.add("Copy Address", Offer::Copy(there.url.clone()));
            menu.rule();
            menu.keyed("Close", Offer::Close(key), Command::CloseTerminal);
            return menu;
        }
        menu.add("Reload", Offer::Page(page, "reload"));
        self.reload_fresh_item(&mut menu, page);
        self.mute_item(&mut menu, page, key);
        menu.add("Copy Address", Offer::Page(page, "copy"));
        menu.add("Open in Default Browser", Offer::Page(page, "external"));
        menu.rule();
        menu.keyed("Close", Offer::Close(key), Command::CloseTerminal);
        menu
    }

    /// Does what was chosen in a page's menu.
    pub(super) fn page_offer(&mut self, view: View, offer: Offer) {
        match offer {
            // The person's own browser goes out from here: a server of another
            // computer is brought here for it, as for a link there.
            Offer::Page(page, "external") if !self.page_computer(page).is_empty() => {
                let address = self.browser(view, &format!("address {page}")).unwrap_or_default();
                self.open_link_in(view, None, &address, Open::Browser);
            }
            Offer::Page(page, what) => {
                let _ = self.browser(view, &format!("perform {page} {what}"));
            }
            _ => {}
        }
    }

    /// Hands what the stand-in told on, as the browser's own would come.
    pub(super) fn settle_pages(&mut self, view: View) {
        while let Some((number, what)) = stand_in(|browser| browser.tells(view)) {
            self.handle(view, Event::Browser { id: number, action: what });
        }
    }

    /// A line of the control channel for the stand-in: what an agent or a
    /// page itself would do. Or for the other window, or whether the door of
    /// another computer's pages lets a connection between two ports in.
    pub(super) fn obey_pages(&mut self, view: View, words: &[&str]) -> Result<String, String> {
        match words {
            ["elsewhere", words @ ..] => self.page_elsewhere(&words.join(" ")),
            ["door-lets", from, at] => {
                let [from, at] = [from, at].map(|port| port.parse().unwrap_or(0));
                Ok(crate::app::door::lets(from, at).to_string())
            }
            _ => stand_in(|browser| browser.obey(view, words)),
        }
    }

    /// `page elsewhere WORDS`: words for the browser from the other window,
    /// which the first of them opens. `show` puts it on the screen, `told`
    /// says what pages told it, the number and the news of each, and with
    /// `close` its pages are this window's again, as they come in front.
    fn page_elsewhere(&mut self, words: &str) -> Result<String, String> {
        if words == "close" {
            self.elsewhere = None;
            return Ok(String::new());
        }
        let there = match &mut self.elsewhere {
            Some(there) => there,
            none => none.insert(Elsewhere::open(self.renderer.device())?),
        };
        match words {
            "show" => there.window.show(),
            "told" => return Ok(there.told.take().join(" ")),
            _ => return there.window.view().browser(words),
        }
        Ok(String::new())
    }
}

/// A window that has pages and nothing else.
pub(super) struct Elsewhere {
    window: Window,
    told: Rc<RefCell<Vec<String>>>,
}

impl Elsewhere {
    fn open(device: &desktop::graphics::Device) -> Result<Elsewhere, String> {
        let told = Rc::<RefCell<Vec<String>>>::default();
        let window = Window::new("Elsewhere", (900.0, 640.0), device, true, true, Box::new(Hearing(told.clone())))?;
        window.view().browser("bind")?;
        Ok(Elsewhere { window, told })
    }
}

/// Keeps what pages told that window.
struct Hearing(Rc<RefCell<Vec<String>>>);

impl Handler for Hearing {
    fn event(&mut self, _: View, event: Event) {
        if let Event::Browser { id, action } = event {
            self.0.borrow_mut().push(format!("{id}:{action}"));
        }
    }
}

/// Where the stand-in keeps the pictures of elements, as the browser does:
/// a folder of the App's own in its temporary folder.
fn pictures_folder() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("moonship-elements-{}", std::process::id()))
}

/// A page of the stand-in.
#[derive(Debug)]
struct Fake {
    number: u32,
    /// The window that has it.
    view: View,
    address: String,
    title: String,
    origin: String,
    agents: Vec<u32>,
    recording: bool,
    words: Vec<&'static str>,
    /// Its browser profile, sound, errors and elements, as `state` tells.
    profile: String,
    muted: bool,
    sound: bool,
    errors: usize,
    elements: Vec<String>,
    pointing: bool,
    /// Its site asks before it is left.
    asks: bool,
    typed: bool,
}

impl Fake {
    /// The computer whose browser it is in: empty for this one's.
    fn computer(&self) -> &str {
        computer_of(&self.profile).unwrap_or_default()
    }
}

thread_local! {
    /// One for all windows, as the browser is.
    static STAND_IN: RefCell<StandIn> = RefCell::default();
}

/// Does something with it. No window is called meanwhile.
pub(super) fn stand_in<R>(act: impl FnOnce(&mut StandIn) -> R) -> R {
    STAND_IN.with_borrow_mut(act)
}

/// Pages kept as words, for tests without Chromium.
#[derive(Default)]
pub(super) struct StandIn {
    on: bool,
    next: u32,
    pages: Vec<Fake>,
    /// The pages closed lately: the window each was in, the number it had,
    /// its address, and the profile it was in.
    closed: Vec<(View, u32, String, String)>,
    /// What it tells the windows next: each its own pages' news.
    told: VecDeque<(View, u32, u32)>,
    /// What it was told to do, and the pages it showed last.
    done: Vec<String>,
    shown: String,
    /// What the window told of the profiles: where new pages open, and
    /// each Terminal's project's.
    new_pages: String,
    terminals: Vec<(u32, String)>,
    /// The cookies given last, by their count.
    imported: usize,
    /// What it was told of the computers last.
    computers: String,
}

impl StandIn {
    /// The next news of the pages of a window.
    fn tells(&mut self, view: View) -> Option<(u32, u32)> {
        let at = self.told.iter().position(|(there, ..)| *there == view)?;
        self.told.remove(at).map(|(_, number, what)| (number, what))
    }

    /// Tells the window of a page something of it.
    fn tell(&mut self, number: u32, what: u32) {
        if let Some(view) = self.pages.iter().find(|page| page.number == number).map(|page| page.view) {
            self.tell_in(view, number, what);
        }
    }

    fn tell_in(&mut self, view: View, number: u32, what: u32) {
        self.told.push_back((view, number, what));
        view.waker().wake();
    }

    fn add(&mut self, view: View, address: &str, origin: String) -> u32 {
        let opener = origin.rsplit(' ').next().and_then(|n| n.parse::<u32>().ok());
        let profile = opener.and_then(|id| self.terminals.iter().find(|(t, _)| *t == id)).map(|(_, p)| p.clone());
        self.add_in(view, address, origin, profile)
    }

    fn add_in(&mut self, view: View, address: &str, origin: String, profile: Option<String>) -> u32 {
        self.next += 1;
        let number = 500_000 + self.next;
        let host = address.split("://").nth(1).and_then(|rest| rest.split('/').next()).unwrap_or_default();
        // A file goes by the title that stands in it.
        let file = address.strip_prefix("file://").and_then(|path| std::fs::read_to_string(path).ok());
        let titled = file.as_deref().and_then(|page| page.split_once("<title>")?.1.split_once("</title>")).map(|(title, _)| title.to_owned());
        let title = titled.unwrap_or_else(|| if host.is_empty() { "New Page".into() } else { host.to_owned() });
        let profile = profile.unwrap_or_else(|| if self.new_pages.is_empty() { "default".into() } else { self.new_pages.clone() });
        self.pages.push(Fake {
            number,
            view,
            address: address.into(),
            title,
            origin,
            words: vec!["fit"],
            profile,
            agents: Vec::new(),
            recording: false,
            muted: false,
            sound: false,
            errors: 0,
            elements: Vec::new(),
            pointing: false,
            asks: false,
            typed: false,
        });
        self.tell_in(view, number, told::OPENED);
        number
    }

    /// What `state N` answers of a page.
    fn state(page: &Fake) -> String {
        format!(
            "{{\"profile\":{},\"muted\":{},\"sound\":{},\"errors\":{},\"elements\":{},\"pointing\":{},\"typed\":{},\"look\":\"{}\"}}",
            crate::json::quoted(&page.profile),
            page.muted,
            page.sound,
            page.errors,
            page.elements.len(),
            page.pointing,
            page.typed,
            page.words.iter().find(|word| matches!(**word, "light" | "dark")).copied().unwrap_or_default()
        )
    }

    /// The words of the browser's profiles and pages' marks.
    fn ask_more(&mut self, view: View, parts: &[&str], words: &str) -> Option<String> {
        Some(match parts {
            ["features"] => "profiles import elements sound errors downloads find computers files".into(),
            ["computers", ..] => {
                self.computers = words.get("computers ".len()..).unwrap_or_default().to_owned();
                String::new()
            }
            ["computer-of", n] => self.page(n).map(|page| page.computer().to_owned()).unwrap_or_default(),
            ["page-profile", computer, _, n] => {
                let computer = if *computer == "-" { "" } else { computer };
                self.page(n).filter(|page| page.computer() == computer).map(|page| page.profile.clone()).unwrap_or_default()
            }
            // It keeps nothing anywhere.
            ["folder", _] => String::new(),
            [word @ ("open-in" | "show-in"), profile, from, url] => {
                let number = self.add_in(view, url, String::new(), Some((*profile).to_owned()));
                self.done.push(format!("{word} {profile} {from} {url}"));
                number.to_string()
            }
            // At once, whatever its site has to say, and for good.
            ["drop", n] => {
                if let Some(at) = n.parse::<u32>().ok().and_then(|n| self.pages.iter().position(|page| page.number == n)) {
                    let page = self.pages.remove(at);
                    self.tell_in(page.view, page.number, told::CLOSED);
                }
                self.done.push(words.to_owned());
                String::new()
            }
            ["retry", _] => {
                self.done.push(words.to_owned());
                String::new()
            }
            ["profiles", ..] => {
                let json = words.get("profiles ".len()..).unwrap_or_default();
                if let Some(value) = crate::json::parse(json) {
                    self.new_pages = value.get("default").and_then(crate::json::Value::as_str).unwrap_or("default").to_owned();
                    self.terminals = match value.get("terminals").map(|v| &v.kind) {
                        Some(crate::json::Kind::Object(members)) => members.iter().filter_map(|m| Some((m.name.parse().ok()?, m.value.as_str()?.to_owned()))).collect(),
                        _ => Vec::new(),
                    };
                }
                String::new()
            }
            ["state", n] => self.page(n).map(|page| Self::state(page)).unwrap_or_default(),
            ["errors", n] => self.page(n).map(|page| {
                let rows: Vec<String> = (0..page.errors.min(50)).map(|i| format!("{{\"kind\":\"error\",\"text\":\"Uncaught TypeError: x{i} is undefined\",\"where\":\"app.js:{}\"}}", 10 + i)).collect();
                format!("[{}]", rows.join(","))
            }).unwrap_or_default(),
            ["elements", n] => self.page(n).map(|page| format!("[{}]", page.elements.join(","))).unwrap_or_default(),
            ["move", n, profile] => {
                let Some(at) = n.parse::<u32>().ok().and_then(|n| self.pages.iter().position(|page| page.number == n)) else { return Some(String::new()) };
                let old = self.pages.remove(at);
                self.tell_in(old.view, old.number, told::CLOSED);
                let number = self.add_in(old.view, &old.address, String::new(), Some((*profile).to_owned()));
                if let Some(page) = self.pages.iter_mut().find(|page| page.number == number) {
                    page.title = old.title;
                }
                number.to_string()
            }
            ["new-in", profile, _] => self.add_in(view, "about:blank", String::new(), Some((*profile).to_owned())).to_string(),
            // From its window to this one: a page, or where one closed.
            ["take", n] => {
                if let Some(page) = self.page(n) {
                    page.view = view;
                }
                let number = n.parse().unwrap_or(0);
                self.closed.iter_mut().filter(|(_, of, ..)| *of == number).for_each(|(there, ..)| *there = view);
                self.done.push(words.to_owned());
                String::new()
            }
            ["cookies", ..] => {
                self.imported = words.matches("\"url\":").count();
                self.tell_in(view, 0, super::browser_more::news::IMPORTED);
                "ok".into()
            }
            ["cookies-result"] => format!("{{\"imported\":{},\"failed\":0,\"replaced\":0}}", self.imported),
            ["forget-element", n, number] => {
                if let Some(page) = self.page(n) {
                    let key = format!("\"number\":{number},");
                    page.elements.retain(|e| !e.contains(&key));
                    let number = page.number;
                    self.tell(number, super::browser_more::news::ELEMENTS);
                }
                "ok".into()
            }
            ["note", ..] => "ok".into(),
            _ => return None,
        })
    }

    /// Whether the site of a page asks before it is left; none where a real
    /// browser has the page.
    pub(super) fn asks(&self, number: u32) -> Option<bool> {
        (self.on && !desktop::browser::available()).then(|| self.pages.iter().any(|page| page.number == number && page.asks))
    }

    /// What an agent in Terminal `terminal` of `computer` asks of a page, by
    /// way of its Core: of that one's browser it has every page, as from
    /// Chromium. What it does with one is told back. None where a real browser
    /// has the pages.
    pub(super) fn agent(&mut self, computer: &str, terminal: u32, args: &[String]) -> Option<Result<Vec<u8>, String>> {
        if !self.on || desktop::browser::available() {
            return None;
        }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let page = |browser: &mut StandIn, n: &str| browser.page(n).map(|page| (page.number, page.computer() == computer)).filter(|(_, reached)| *reached).map(|(number, _)| number);
        let missing = || Err("No such page. Use browser list for open pages.".to_owned());
        Some(match args[..] {
            ["list"] => {
                let row = |page: &Fake| {
                    let [url, title, profile] = [&page.address, &page.title, &page.profile].map(|words| crate::json::quoted(words));
                    format!("{{\"page\":{},\"url\":{url},\"title\":{title},\"in\":{profile}}}", page.number)
                };
                let rows: Vec<String> = self.pages.iter().filter(|page| page.computer() == computer).map(row).collect();
                Ok(format!("[{}]\n", rows.join(",")).into_bytes())
            }
            ["open", ref options @ .., url] => {
                let origin = if options.contains(&"--background") { "agent-background" } else { "agent" };
                let first = windows::with("", &sidebar::Holds::Everything)?;
                let named = options.iter().position(|option| *option == "--profile").and_then(|at| options.get(at + 1)).map(|profile| (*profile).to_owned());
                let profile = named.or_else(|| (!computer.is_empty()).then(|| format!("@{computer}")));
                let number = match profile {
                    Some(profile) => self.add_in(first, url, format!("{origin} {terminal}"), Some(profile)),
                    None => self.add(first, url, format!("{origin} {terminal}")),
                };
                Ok(format!("{number}\n").into_bytes())
            }
            ["close", n] => match page(self, n) {
                Some(number) => {
                    let view = self.page(n)?.view;
                    self.ask(view, &format!("close {number}"));
                    Ok("closed\n".into())
                }
                None => missing(),
            },
            // As a picture, and as long as one.
            ["screenshot", n] => page(self, n).map_or_else(missing, |_| Ok([&b"\x89PNG\r\n\x1a\n"[..], &[7; 300_000]].concat())),
            [_, n, ..] => page(self, n).map_or_else(missing, |_| Ok(format!("{terminal} {}\n", args.join(" ")).into_bytes())),
            _ => Err("browser help lists the commands".into()),
        })
    }

    fn page(&mut self, number: &str) -> Option<&mut Fake> {
        let number: u32 = number.parse().ok()?;
        self.pages.iter_mut().find(|page| page.number == number)
    }

    fn ask(&mut self, view: View, words: &str) -> String {
        let parts: Vec<_> = words.split(' ').collect();
        if let Some(answer) = self.ask_more(view, &parts, words) {
            return answer;
        }
        let answer = match parts[..] {
            ["open" | "show", _, url] => self.add(view, url, String::new()).to_string(),
            ["new", _] => self.add(view, "about:blank", String::new()).to_string(),
            ["closed", ref of @ ..] => {
                let of = of.first().and_then(|of| of.strip_prefix('@')).unwrap_or_default();
                self.closed.iter().rfind(|(there, .., profile)| *there == view && computer_of(profile).unwrap_or_default() == of).map(|(_, number, ..)| number.to_string()).unwrap_or_default()
            }
            ["reopen", _, ref of @ ..] => {
                let of = of.first().and_then(|of| of.strip_prefix('@')).unwrap_or_default();
                match self.closed.iter().rposition(|(there, .., profile)| *there == view && computer_of(profile).unwrap_or_default() == of).map(|at| self.closed.remove(at)) {
                    Some((.., address, profile)) => self.add_in(view, &address, String::new(), Some(profile)).to_string(),
                    None => String::new(),
                }
            }
            ["title", n] => self.page(n).map(|page| page.title.clone()).unwrap_or_default(),
            ["address", n] => self.page(n).map(|page| page.address.clone()).unwrap_or_default(),
            ["origin", n] => self.page(n).map(|page| page.origin.clone()).unwrap_or_default(),
            ["activity", n] => self.page(n).map(|page| {
                let ids: Vec<_> = page.agents.iter().map(u32::to_string).collect();
                format!("{} {}", u8::from(page.recording), ids.join(" ")).trim_end().to_owned()
            }).unwrap_or_default(),
            ["menu", n] => self.page(n).map(|page| {
                let mut words = page.words.clone();
                if page.address.starts_with("http") {
                    words.push("web");
                }
                if page.recording {
                    words.push("recording");
                }
                words.join(" ")
            }).unwrap_or_default(),
            ["close", n] => {
                // One whose site asks stays until the person agrees.
                if let Some(at) = n.parse::<u32>().ok().and_then(|n| self.pages.iter().position(|page| page.number == n && !page.asks)) {
                    let page = self.pages.remove(at);
                    // Its elements' pictures go with it, as the browser's do.
                    let prefix = format!("element-{}-", page.number);
                    for entry in std::fs::read_dir(pictures_folder()).into_iter().flatten().flatten() {
                        if entry.file_name().to_string_lossy().starts_with(&prefix) {
                            let _ = std::fs::remove_file(entry.path());
                        }
                    }
                    if page.address.starts_with("http") && there(&page.profile).1 != PRIVATE {
                        self.closed.push((page.view, page.number, page.address, page.profile));
                    }
                    self.tell_in(page.view, page.number, told::CLOSED);
                }
                String::new()
            }
            ["perform", n, what] => {
                if let Some(page) = self.page(n) {
                    match what {
                        "record" => {
                            page.recording = !page.recording;
                            let number = page.number;
                            self.tell(number, told::ACTIVITY);
                        }
                        "fit" | "phone" | "tablet" => {
                            page.words.retain(|w| !matches!(*w, "fit" | "phone" | "tablet"));
                            page.words.push(if what == "fit" { "fit" } else if what == "phone" { "phone" } else { "tablet" });
                        }
                        // Without a choice its pages see a dark system: what
                        // switches a light one over chooses nothing.
                        "light" | "dark" | "follow" | "switch-look" => {
                            let light = page.words.contains(&"light");
                            let now = if what == "switch-look" && !light { "light" } else { what };
                            page.words.retain(|word| !matches!(*word, "light" | "dark"));
                            page.words.extend(["light", "dark"].into_iter().filter(|look| *look == now));
                            let number = page.number;
                            self.tell(number, crate::app::window::browser_more::news::STATE);
                        }
                        "annotate" if !page.words.contains(&"draft") => page.words.push("draft"),
                        "mute" | "unmute" => {
                            page.muted = what == "mute";
                            let number = page.number;
                            self.tell(number, crate::app::window::browser_more::news::STATE);
                        }
                        "pick-many" => {
                            page.pointing = !page.pointing;
                            let number = page.number;
                            self.tell(number, crate::app::window::browser_more::news::STATE);
                        }
                        "elements-clear" | "elements-sent" => {
                            page.elements.clear();
                            let number = page.number;
                            self.tell(number, crate::app::window::browser_more::news::ELEMENTS);
                        }
                        _ => {}
                    }
                }
                self.done.push(words.to_owned());
                String::new()
            }
            ["layout", ..] => {
                self.shown = parts[1..].iter().map(|slot| slot.split(',').next().unwrap_or_default()).collect::<Vec<_>>().join(" ");
                String::new()
            }
            _ => String::new(),
        };
        if !matches!(parts[0], "layout" | "title" | "address" | "origin" | "activity" | "menu" | "perform" | "drag-on" | "drag-off" | "color" | "agents" | "agents-on") {
            self.done.push(words.to_owned());
        }
        answer
    }

    /// `page sound|errors|point …` below; `page on`, `page agent TERMINAL URL`, `page background TERMINAL URL`, `page
    /// popup PAGE URL`, `page title PAGE WORDS`, `page agents PAGE IDS`,
    /// `page closes PAGE`, `page asks PAGE` (its site, before it is left),
    /// `page typed PAGE`, `page pressed PAGE`, `page key-close PAGE`, `page
    /// done`, `page shown`, `page computers`.
    fn obey(&mut self, view: View, words: &[&str]) -> Result<String, String> {
        // An agent's page comes to the first window, and one that a page
        // opens to that page's.
        let first = windows::with("", &sidebar::Holds::Everything).unwrap_or(view);
        match words {
            ["on"] => {
                // As the browser starts: the picture folders of an App that
                // is gone go, which in a test's folder is any but this one's.
                let own = pictures_folder();
                for entry in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let pid = name.strip_prefix("moonship-elements-").filter(|pid| !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit()));
                    if pid.is_some() && entry.path() != own && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                        let _ = std::fs::remove_dir_all(entry.path());
                    }
                }
                self.on = true;
                Ok(String::new())
            }
            _ if !self.on => Err("page on first".into()),
            ["agent", terminal, url] => Ok(self.add(first, url, format!("agent {terminal}")).to_string()),
            ["background", terminal, url] => Ok(self.add(first, url, format!("agent-background {terminal}")).to_string()),
            ["popup", from, url] => {
                let there = self.page(from).map_or(first, |page| page.view);
                Ok(self.add(there, url, format!("page {from}")).to_string())
            }
            ["show", n] => {
                let number = self.page(n).map(|page| page.number).ok_or("no such page")?;
                self.tell(number, told::SHOW);
                Ok(String::new())
            }
            ["title", n, title @ ..] => {
                let page = self.page(n).ok_or("no such page")?;
                page.title = title.join(" ");
                let number = page.number;
                self.tell(number, told::TITLE);
                Ok(String::new())
            }
            ["agents", n, ids @ ..] => {
                let page = self.page(n).ok_or("no such page")?;
                page.agents = ids.iter().filter_map(|id| id.parse().ok()).collect();
                let number = page.number;
                self.tell(number, told::ACTIVITY);
                Ok(String::new())
            }
            ["closes", n] => {
                if let Some(page) = self.page(n) {
                    page.asks = false;
                }
                self.ask(view, &format!("close {n}"));
                Ok(String::new())
            }
            ["asks", n] => {
                self.page(n).ok_or("no such page")?.asks = true;
                Ok(String::new())
            }
            ["typed", n] => {
                let page = self.page(n).ok_or("no such page")?;
                page.typed = true;
                let number = page.number;
                self.tell(number, super::browser_more::news::STATE);
                Ok(String::new())
            }
            ["pressed", n] => {
                let number = self.page(n).map(|page| page.number).ok_or("no such page")?;
                self.tell(number, told::PRESSED);
                Ok(String::new())
            }
            ["computers"] => Ok(self.computers.clone()),
            ["key-close", n] => {
                let number = self.page(n).map(|page| page.number).ok_or("no such page")?;
                self.tell(number, told::CLOSE);
                Ok(String::new())
            }
            ["new", n] => {
                let number = self.page(n).map(|page| page.number).ok_or("no such page")?;
                self.tell(number, told::NEW);
                Ok(String::new())
            }
            // A page's marks: `page sound N on|off`, `page errors N COUNT`,
            // `page point N COUNT` (that many elements pointed at, and
            // pointing done).
            ["sound", n, on] => {
                let page = self.page(n).ok_or("no such page")?;
                page.sound = *on == "on";
                let number = page.number;
                self.tell(number, super::browser_more::news::STATE);
                Ok(String::new())
            }
            ["errors", n, count] => {
                let page = self.page(n).ok_or("no such page")?;
                page.errors = count.parse().map_err(|_| "a count")?;
                let number = page.number;
                self.tell(number, super::browser_more::news::STATE);
                Ok(String::new())
            }
            ["point", n, count, pictures @ ..] => {
                // With a folder, each element's picture is NUMBER.png in it,
                // kept as the browser keeps one: a copy in the App's own
                // folder, named by its page, that goes with the page.
                let folder = pictures.first().map(|folder| (*folder).to_owned());
                let page = self.page(n).ok_or("no such page")?;
                let kept = |i: usize| {
                    let Some(folder) = &folder else { return String::new() };
                    let given = format!("{folder}/{}.png", i + 1);
                    let own = pictures_folder();
                    let to = own.join(format!("element-{}-{}.png", page.number, i + 1));
                    let made = std::fs::create_dir_all(&own).and_then(|()| std::fs::copy(&given, &to));
                    if made.is_ok() { to.to_string_lossy().into_owned() } else { given }
                };
                let kept: Vec<String> = (0..count.parse::<usize>().map_err(|_| "a count")?).map(kept).collect();
                let count: usize = count.parse().map_err(|_| "a count")?;
                let (address, title) = (page.address.clone(), page.title.clone());
                // The fifth is a strip of words, the sixth a frame of
                // another site, kept whole.
                let picked = [("button", "Sign in", "main > form > button.primary", 150, 46), ("h1", "Welcome back", "main > h1", 328, 56), ("a", "Forgot your password?", "form > a.quiet", 190, 24), ("input", "", "form > input[name=email]", 400, 48), ("p", "Plain words of the page under its heading", "main > p.lead", 664, 19), ("iframe", "", "#checkout", 320, 120)];
                page.elements = (0..count).map(|i| {
                    let (tag, text, selector, w, h) = picked[i % picked.len()];
                    let (outside, frame) = if tag == "iframe" { (true, "https://pay.example.com/checkout") } else { (false, "") };
                    format!("{{\"number\":{},\"tag\":\"{tag}\",\"selector\":\"{selector}\",\"text\":\"{text}\",\"html\":\"<{tag}>{text}</{tag}>\",\"role\":\"\",\"name\":\"{text}\",\"styles\":{{\"color\":\"rgb(17, 24, 39)\"}},\"rect\":{{\"x\":40,\"y\":{},\"width\":{w},\"height\":{h}}},\"url\":{},\"title\":{},\"picture\":{},\"note\":\"\",\"outside\":{outside},\"address\":\"{frame}\"}}", i + 1, 80 + 60 * i, crate::json::quoted(&address), crate::json::quoted(&title), crate::json::quoted(&kept[i]))
                }).collect();
                page.pointing = false;
                let number = page.number;
                self.tell(number, super::browser_more::news::ELEMENTS);
                Ok(String::new())
            }
            ["done"] => Ok(self.done.join("\n")),
            ["shown"] => Ok(self.shown.clone()),
            _ => Err("not a page line".into()),
        }
    }
}

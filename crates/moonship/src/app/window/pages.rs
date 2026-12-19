//! The browser's pages in the window: how one opens and where it goes, what
//! the browser tells of them, and the menu of one. The browser itself is
//! native; it is told what to do in words, a page by its number.
//!
//! With `--control` and no browser, a stand-in asked for by `page on` keeps
//! pages as words, so that the window's part can be tested without Chromium.
use super::*;
use super::menu::{COMMAND, Menu, Offer, SHIFTED};
use crate::app::browser_pane::Dock;
use crate::app::sidebar::Opening;
use std::collections::VecDeque;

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
}

impl Viewer {
    /// Whether pages can be opened here: on this computer, with Chromium.
    pub(super) fn has_browser(&self) -> bool {
        !self.connection.remote() && (desktop::browser::available() || self.stand_in.on)
    }

    /// Tells the browser what to do.
    pub(super) fn browser(&mut self, view: View, words: &str) -> Result<String, String> {
        if self.stand_in.on && !desktop::browser::available() {
            return Ok(self.stand_in.ask(words));
        }
        view.browser(words)
    }

    /// Opens a page, or a new one where `url` is none: where it goes as it
    /// was asked for, in front if it comes there.
    pub(super) fn open_page(&mut self, view: View, opener: u32, url: Option<&str>, opening: Opening) -> Result<u32, String> {
        let from = self.bar.as_ref().and_then(|bar| bar.browsers.opener(opener)).unwrap_or(opener);
        let words = match url {
            Some(url) => format!("open {from} {url}"),
            None => format!("new {from}"),
        };
        self.sync_browser_profiles(view);
        let number = self.browser(view, &words)?.trim().parse::<u32>().map_err(|_| String::from("The browser did not open the page."))?;
        self.place_page(view, number, opener, opening);
        Ok(number)
    }

    /// A page's toolbar is of the card it lies in, light or dark as the
    /// theme is.
    pub(super) fn paint_pages(&mut self, view: View) {
        let [r, g, b] = self.theme.background;
        let mode = if self.theme.is_dark() { "dark" } else { "light" };
        let _ = self.browser(view, &format!("color {r} {g} {b} {mode}"));
    }

    pub(super) fn place_page(&mut self, view: View, number: u32, opener: u32, opening: Opening) {
        self.paint_pages(view);
        let Some(bar) = &mut self.bar else { return };
        let (key, front) = bar.open_page(number, opener, opening);
        if let Ok(title) = self.browser(view, &format!("title {number}"))
            && let Some(bar) = &mut self.bar
        {
            bar.browsers.set_title(number, &title);
        }
        self.ask_page_state(view, number);
        if front {
            self.look_at(view, key);
        } else {
            self.place();
        }
        view.request_frame();
    }

    /// What the browser told of a page.
    pub(super) fn page_told(&mut self, view: View, number: u32, what: u32) {
        if self.browser_news(view, number, what) {
            return;
        }
        let Some(bar) = &self.bar else { return };
        let key = bar.browsers.key(number);
        match what {
            // One opened while another computer was in front comes as it
            // tells something next.
            _ if key.is_none() && what != told::CLOSED => {
                let origin = self.browser(view, &format!("origin {number}")).unwrap_or_default();
                let Some(bar) = &self.bar else { return };
                let words: Vec<_> = origin.split(' ').collect();
                let (opener, opening) = match words[..] {
                    ["agent", terminal] => (terminal.parse().unwrap_or(0), Opening::Agent { background: false }),
                    ["agent-background", terminal] => (terminal.parse().unwrap_or(0), Opening::Agent { background: true }),
                    ["page", page] if let Some(from) = page.parse().ok().and_then(|page| bar.browsers.key(page)) => (from, Opening::After(from)),
                    _ => (bar.selection().unwrap_or(0), Opening::Tab),
                };
                self.place_page(view, number, opener, opening);
            }
            told::TITLE => {
                if let Ok(title) = self.browser(view, &format!("title {number}"))
                    && let Some(bar) = &mut self.bar
                {
                    bar.browsers.set_title(number, &title);
                    bar.lay_out(self.size, self.glyphs.scale);
                    view.request_frame();
                }
            }
            told::CLOSED => self.page_closed(view, number),
            told::PRESSED if let Some(key) = key && bar.browsers.active != Some(number) => self.select(view, key, false),
            told::ACTIVITY => {
                let words = self.browser(view, &format!("activity {number}")).unwrap_or_default();
                let mut words = words.split(' ');
                let recording = words.next() == Some("1");
                let agents = words.filter_map(|id| id.parse().ok()).collect();
                if let Some(bar) = &mut self.bar
                    && bar.browsers.set_activity(number, agents, recording)
                {
                    bar.lay_out(self.size, self.glyphs.scale);
                    view.request_frame();
                }
            }
            told::SHOW if let Some(key) = key => self.select(view, key, false),
            told::NEW if let Some(key) = key => {
                let _ = self.open_page(view, key, None, Opening::Tab);
            }
            told::RECONCILE if bar.browsers.active == Some(number) => {
                let _ = self.browser(view, &format!("focus {number}"));
            }
            _ => {}
        }
    }

    /// A page closed: what was beside it or after it comes in front, if it
    /// was in front.
    fn page_closed(&mut self, view: View, number: u32) {
        let Some(bar) = &mut self.bar else { return };
        let Some(key) = bar.browsers.key(number) else { return };
        let front = bar.browsers.active == Some(number);
        let order = bar.tab_order();
        let at = order.iter().position(|&id| id == key);
        let Some((dock, ..)) = bar.browsers.close(number) else { return };
        bar.lay_out(self.size, self.glyphs.scale);
        if front {
            let next = match dock {
                Dock::Beside(terminal) => Some(terminal),
                Dock::Tab(_) => at.and_then(|at| order.get(at + 1).or(at.checked_sub(1).and_then(|before| order.get(before))).copied()),
            };
            match next.filter(|&id| bar.has_terminal(id)) {
                Some(id) => self.look_at(view, id),
                None => {
                    if let Some(id) = bar.focus() {
                        self.look_at(view, id);
                    } else {
                        self.show(view);
                    }
                }
            }
        } else {
            self.show(view);
        }
        view.request_frame();
    }

    /// The browser's commands of the menu bar.
    pub(super) fn browser_command(&mut self, view: View, command: Command) {
        if !self.has_browser() {
            return;
        }
        let Some(bar) = &self.bar else { return };
        let here = bar.selection().unwrap_or(0);
        match command {
            // From a page back to its Terminal; else to the page used last
            // here, or a new one.
            Command::Browser if bar.browsers.active.is_some() => {
                if let Some(id) = bar.focus().filter(|&id| bar.same_workspace(id, here)) {
                    self.look_at(view, id);
                }
            }
            Command::Browser if let Some(key) = bar.last_page().and_then(|page| bar.browsers.key(page)) => self.look_at(view, key),
            Command::Browser | Command::BrowserTab => {
                if let Err(reason) = self.open_page(view, here, None, Opening::Tab) {
                    eprintln!("moonship: {reason}");
                }
            }
            Command::ReopenBrowser => {
                let from = bar.browsers.opener(here).unwrap_or(here);
                if let Ok(number) = self.browser(view, &format!("reopen {from}"))
                    && let Ok(number) = number.trim().parse()
                {
                    self.place_page(view, number, here, Opening::Tab);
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

    /// Shows the page a workspace of this computer comes back to, if any.
    pub(super) fn resume_page(&mut self, view: View, computer: &str, workspace: &str) -> bool {
        let here = computer == self.connection.name() && !self.connection.stale();
        let Some(key) = self.bar.as_ref().filter(|_| here).and_then(|bar| bar.page_to_resume(workspace)) else { return false };
        self.look_at(view, key);
        true
    }

    /// Closes a page, as its cross or ⌘W does.
    pub(super) fn close_page(&mut self, view: View, key: u32) -> bool {
        let Some(page) = self.bar.as_ref().and_then(|bar| bar.browsers.page(key)) else { return false };
        let _ = self.browser(view, &format!("close {page}"));
        true
    }

    /// What can be done with a page besides what its tab's menu has: as
    /// the browser tells what holds of it now.
    pub(super) fn page_menu(&mut self, view: View, key: u32) -> bool {
        let Some(page) = self.bar.as_ref().and_then(|bar| bar.browsers.page(key)) else { return false };
        let state = self.browser(view, &format!("menu {page}")).unwrap_or_default();
        let holds = |word: &str| state.split(' ').any(|w| w == word);
        let mut menu = Menu::new();
        if holds("web") {
            menu.add("Open in Default Browser", Offer::Page(page, "external"));
        }
        menu.rule();
        // Where elements are pointed at one after another, that takes the
        // place of one alone.
        if !self.browser_can(view, "elements") {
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
        let size = if holds("phone") { "phone" } else if holds("tablet") { "tablet" } else { "fit" };
        menu.choose("Full Size", size == "fit", Offer::Page(page, "fit"));
        menu.choose("Phone Size", size == "phone", Offer::Page(page, "phone"));
        menu.choose("Tablet Size", size == "tablet", Offer::Page(page, "tablet"));
        menu.command("Developer Tools", Offer::Page(page, "tools"), "i", COMMAND | modifiers::OPTION);
        menu.rule();
        self.browser_page_items(view, &mut menu, page, key);
        menu.rule();
        self.place_items(&mut menu, key);
        let under = self.bar.as_ref().and_then(|bar| bar.button_rect(Button::PageMenu(key)));
        self.offer_at(view, menu, under);
        true
    }

    /// Where a page can go: beside a Terminal, or to its own tab.
    pub(super) fn place_items(&self, menu: &mut Menu, key: u32) {
        let Some(bar) = &self.bar else { return };
        if bar.browsers.host(key).is_some() {
            menu.add("Move to Its Own Tab", Offer::PageTab(key));
        } else if bar.terminal_for(key).is_some() {
            menu.add("Put Beside Terminal", Offer::PageBeside(key));
        }
    }

    /// The menu of a page's tab.
    pub(super) fn page_tab_menu(&self, key: u32) -> Menu {
        let mut menu = Menu::new();
        let Some(page) = self.bar.as_ref().and_then(|bar| bar.browsers.page(key)) else { return menu };
        menu.add("Reload", Offer::Page(page, "reload"));
        self.browser_tab_items(&mut menu, page, key);
        menu.add("Copy Address", Offer::Page(page, "copy"));
        menu.add("Open in Default Browser", Offer::Page(page, "external"));
        menu.rule();
        self.place_items(&mut menu, key);
        menu.rule();
        menu.command("Close", Offer::Close(key), "w", COMMAND);
        menu
    }

    /// Does what was chosen in a page's menu.
    pub(super) fn page_offer(&mut self, view: View, offer: Offer) {
        match offer {
            Offer::Page(page, what) => {
                let _ = self.browser(view, &format!("perform {page} {what}"));
            }
            Offer::PageTab(key) => {
                if let Some(bar) = &mut self.bar {
                    bar.page_to_tab(key);
                }
                self.look_at(view, key);
            }
            Offer::PageBeside(key) if self.bar.as_mut().and_then(|bar| bar.page_beside(key)).is_some() => self.look_at(view, key),
            _ => {}
        }
    }

    /// Hands what the stand-in told on, as the browser's own would come.
    pub(super) fn settle_pages(&mut self, view: View) {
        while let Some((number, what)) = self.stand_in.told.pop_front() {
            self.handle(view, Event::Browser { id: number, action: what });
        }
    }

    /// A line of the control channel for the stand-in: what an agent or a
    /// page itself would do.
    pub(super) fn obey_pages(&mut self, words: &[&str]) -> Result<String, String> {
        self.stand_in.obey(words)
    }
}

/// A page of the stand-in.
#[derive(Debug, Default)]
struct Fake {
    number: u32,
    address: String,
    title: String,
    origin: String,
    agents: Vec<u32>,
    recording: bool,
    words: Vec<&'static str>,
}

/// Pages kept as words, for tests without Chromium.
#[derive(Default)]
pub(super) struct StandIn {
    on: bool,
    next: u32,
    pages: Vec<Fake>,
    closed: Vec<String>,
    /// What it tells the window next.
    told: VecDeque<(u32, u32)>,
    /// What it was told to do, and the pages it showed last.
    done: Vec<String>,
    shown: String,
}

impl StandIn {
    fn add(&mut self, address: &str, origin: String) -> u32 {
        self.next += 1;
        let number = 500_000 + self.next;
        let host = address.split("://").nth(1).and_then(|rest| rest.split('/').next()).unwrap_or_default();
        let title = if host.is_empty() { "New Page".into() } else { host.to_owned() };
        self.pages.push(Fake { number, address: address.into(), title, origin, words: vec!["fit"], ..Fake::default() });
        self.told.push_back((number, told::OPENED));
        number
    }

    fn page(&mut self, number: &str) -> Option<&mut Fake> {
        let number: u32 = number.parse().ok()?;
        self.pages.iter_mut().find(|page| page.number == number)
    }

    fn ask(&mut self, words: &str) -> String {
        let parts: Vec<_> = words.split(' ').collect();
        let answer = match parts[..] {
            ["open", _, url] => self.add(url, String::new()).to_string(),
            ["new", _] => self.add("about:blank", String::new()).to_string(),
            ["reopen", _] => match self.closed.pop() {
                Some(address) => self.add(&address, String::new()).to_string(),
                None => String::new(),
            },
            ["title", n] => self.page(n).map(|page| page.title.clone()).unwrap_or_default(),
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
                if let Some(at) = n.parse::<u32>().ok().and_then(|n| self.pages.iter().position(|page| page.number == n)) {
                    let page = self.pages.remove(at);
                    self.closed.push(page.address);
                    self.told.push_back((page.number, told::CLOSED));
                }
                String::new()
            }
            ["perform", n, what] => {
                if let Some(page) = self.page(n) {
                    match what {
                        "record" => {
                            page.recording = !page.recording;
                            let number = page.number;
                            self.told.push_back((number, told::ACTIVITY));
                        }
                        "fit" | "phone" | "tablet" => {
                            page.words.retain(|w| !matches!(*w, "fit" | "phone" | "tablet"));
                            page.words.push(if what == "fit" { "fit" } else if what == "phone" { "phone" } else { "tablet" });
                        }
                        "annotate" if !page.words.contains(&"draft") => page.words.push("draft"),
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
        if !matches!(parts[0], "layout" | "title" | "origin" | "activity" | "menu" | "perform" | "drag-on" | "drag-off" | "color" | "agents") {
            self.done.push(words.to_owned());
        }
        answer
    }

    /// `page on`, `page agent TERMINAL URL`, `page background TERMINAL URL`, `page
    /// popup PAGE URL`, `page title PAGE WORDS`, `page agents PAGE IDS`,
    /// `page closes PAGE`, `page done`, `page shown`.
    fn obey(&mut self, words: &[&str]) -> Result<String, String> {
        match words {
            ["on"] => {
                self.on = true;
                Ok(String::new())
            }
            _ if !self.on => Err("page on first".into()),
            ["agent", terminal, url] => Ok(self.add(url, format!("agent {terminal}")).to_string()),
            ["background", terminal, url] => Ok(self.add(url, format!("agent-background {terminal}")).to_string()),
            ["popup", from, url] => Ok(self.add(url, format!("page {from}")).to_string()),
            ["show", n] => {
                let number = self.page(n).map(|page| page.number).ok_or("no such page")?;
                self.told.push_back((number, told::SHOW));
                Ok(String::new())
            }
            ["title", n, title @ ..] => {
                let page = self.page(n).ok_or("no such page")?;
                page.title = title.join(" ");
                let number = page.number;
                self.told.push_back((number, told::TITLE));
                Ok(String::new())
            }
            ["agents", n, ids @ ..] => {
                let page = self.page(n).ok_or("no such page")?;
                page.agents = ids.iter().filter_map(|id| id.parse().ok()).collect();
                let number = page.number;
                self.told.push_back((number, told::ACTIVITY));
                Ok(String::new())
            }
            ["closes", n] => {
                self.ask(&format!("close {n}"));
                Ok(String::new())
            }
            ["new", n] => {
                let number = self.page(n).map(|page| page.number).ok_or("no such page")?;
                self.told.push_back((number, told::NEW));
                Ok(String::new())
            }
            ["done"] => Ok(self.done.join("\n")),
            ["shown"] => Ok(self.shown.clone()),
            _ => Err("not a page line".into()),
        }
    }
}

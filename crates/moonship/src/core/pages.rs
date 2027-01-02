//! The pages of this computer's browser (ADR-0073). A window draws them: the
//! one on this computer, or one on another that is connected with it, with
//! everything a page loads going out from here. So a page is wherever the
//! person is, and still this computer's, as its Terminals are.
//!
//! Nobody can call a window over a Bridge. Each keeps a connection here, begun
//! with `window`, on which it tells its pages and the Terminals the person
//! uses in it, and is asked what the agents here want of a page. This Core
//! decides which window a new page opens in, and gives every page the one
//! number by which all know it.
//!
//! A window whose computer sleeps or lost its way is away: its pages are
//! still there, and have the same numbers once it is back. One that was
//! closed says so, and its pages are gone.
use super::*;
use crate::app::browser_agents::Asker;
use crate::app::browser_profiles::{DEFAULT, Profiles};
use crate::browser::{FOREIGN, LIMIT, NOBODY, NO_PAGE};
use crate::chat::js::J;
use crate::sys::Waits as _;

/// The timer that looks whether a window that was asked is still there.
pub(super) const TIMER: usize = (1 << 39) + 3;
/// How long a window has to say that it was asked. A Bridge takes a
/// connection for lost as soon, so that nothing asked before is done after.
const TAKES: Duration = Duration::from_secs(12);
/// How long the windows have to come back to a Core that begins anew, as in an
/// update: what an agent asks waits until then. So does what a window was
/// asked as its connection ended: one link gives way to the next at times.
const RETURNS: Duration = Duration::from_secs(3);
/// How long the pages of a window that is away are kept.
const KEPT: Duration = Duration::from_secs(24 * 60 * 60);
/// How many windows, and how many pages of one.
const WINDOWS: usize = 32;
const PAGES: usize = 200;

/// What is to be sent, to whom.
type Sends = Vec<(RawFd, Reply)>;

struct Window {
    /// The App's process, by a name of its own for as long as it runs; the
    /// computer it runs on; and how a sentence names that.
    run: String,
    device: String,
    name: String,
    /// On this computer.
    here: bool,
    /// Its connection, or since when it has had none.
    at: Result<RawFd, Instant>,
    /// When a person used it last.
    used: Option<Instant>,
    /// Whether it knows of the browser's profiles, and which are whose.
    profiles: bool,
    /// Its pages that another window took meanwhile, until it let go of them.
    taken: BTreeSet<u32>,
    /// The pages of others, as it was told them last.
    told: Vec<u8>,
}

impl Window {
    /// Where its pages are, as an agent here is told: of this computer's own
    /// window nothing is said.
    fn place(&self) -> Option<&str> {
        (!self.here).then_some(self.name.as_str())
    }

    /// Whether it is away for longer than one link takes to give way to the
    /// next: until then, what it is asked waits for it.
    fn gone(&self, now: Instant) -> bool {
        self.at.is_err_and(|since| now >= since + RETURNS)
    }

    fn away(&self) -> String {
        match self.place() {
            Some(name) => format!("The window on {name} is away. The page is still open there; it answers again once the computer is back."),
            None => "The window does not answer. Try again in a moment.".into(),
        }
    }
}

/// A page, by its number here.
struct Page {
    /// The window that shows it, and its number there.
    run: String,
    there: u32,
    /// What that window told of it.
    row: J,
    /// The Terminal it was opened from, 0 where a person opened it, and when
    /// its agent used it last.
    terminal: u32,
    used: u64,
}

struct Call {
    asker: RawFd,
    caller: u32,
    run: String,
    asks: Asks,
    /// The words of it and who asks (`Asker`), for a window that did not hear
    /// them.
    words: Vec<String>,
    who: Vec<u8>,
    /// Whether that said that it was asked, and until when it has to, or has
    /// to be back.
    took: bool,
    until: Option<Instant>,
}

#[derive(Clone, Copy, PartialEq)]
enum Asks {
    Open,
    /// Of the page with this number.
    Page(u32),
    /// The rows of one window, for the list of this number.
    Rows(u32),
    Other,
}

/// A list of all pages that is being put together.
struct Listing {
    asker: RawFd,
    /// The window whose current page is the agent's.
    current: Option<String>,
    waits: usize,
    rows: Vec<(u32, String)>,
    /// Who asks for it: what a window told last is shown to that one as the
    /// window itself would.
    who: Vec<u8>,
}

#[derive(Default)]
pub(super) struct Pages {
    windows: Vec<Window>,
    pages: BTreeMap<u32, Page>,
    /// Every number a page ever had here, with its window and its number
    /// there: none is given twice.
    given: BTreeMap<u32, (String, u32)>,
    /// Those that an agent has from a list, and of which the window did not
    /// tell by itself yet: it may go on with one at once.
    listed: BTreeSet<u32>,
    /// When the person used each Terminal last, by the window.
    claims: BTreeMap<u32, BTreeMap<String, Instant>>,
    /// The pages on their way to another window.
    moves: BTreeMap<u32, String>,
    calls: BTreeMap<u32, Call>,
    lists: BTreeMap<u32, Listing>,
    /// Counts the calls and the lists, and every use.
    count: u32,
    uses: u64,
    /// Until when the windows may come back, and who waits for that.
    returns: Option<Instant>,
    waiting: Vec<(RawFd, u32, Vec<String>, Vec<u8>)>,
    /// The windows have to hear anew what the others show.
    changed: bool,
}

fn failed(reason: impl Into<String>) -> Reply {
    Reply::Failed { reason: reason.into() }
}

fn asks(words: Vec<String>, payload: Vec<u8>) -> Reply {
    Reply::Browser { words, payload }
}

/// What no page and no window is known for. An App of before keeps no
/// connection here: where one of this computer keeps none, whoever asks looks
/// for that one itself (`browser::exchange`).
fn unknown(here: bool, asker: RawFd, reason: impl Into<String>) -> Sends {
    let reason = reason.into();
    vec![(asker, if here { failed(reason) } else { asks(vec!["else".into()], reason.into_bytes()) })]
}

/// What a command printed, and that it ended well.
fn printed(asker: RawFd, bytes: Vec<u8>) -> Sends {
    vec![(asker, Reply::Output { bytes }), (asker, Reply::Exited { status: 0 })]
}

impl Pages {
    /// The windows there were have to begin anew.
    pub(super) fn begun_anew(&mut self, now: Instant) {
        self.returns = Some(now + RETURNS);
    }

    fn window_at(&mut self, client: RawFd) -> Option<&mut Window> {
        self.windows.iter_mut().find(|window| window.at == Ok(client))
    }

    fn window(&self, run: &str) -> Option<&Window> {
        self.windows.iter().find(|window| window.run == run)
    }

    /// Whether `client` is one that a window keeps.
    pub(super) fn keeps(&self, client: RawFd) -> bool {
        self.windows.iter().any(|window| window.at == Ok(client))
    }

    /// A number for a call or a list: none that the Core before this one gave,
    /// as a window does nothing twice that it is asked again.
    fn next(&mut self) -> u32 {
        if self.count == 0 {
            let mut first = [0; 4];
            let _ = crate::sys::random(&mut first);
            self.count = u32::from_le_bytes(first) >> 1;
        }
        self.count = self.count.wrapping_add(1).max(1);
        self.count
    }

    fn used(&mut self) -> u64 {
        self.uses += 1;
        self.uses
    }

    /// Begins a window's connection: the one of the same App again, or a new
    /// one, which ends what the App before it on that computer left.
    pub(super) fn begins(&mut self, client: RawFd, words: &[&str], now: Instant) -> Option<Sends> {
        let &[run, device, name, place] = words else { return None };
        let here = place == "here";
        if run.is_empty() || device.is_empty() || name.is_empty() || !matches!(place, "here" | "over") {
            return None;
        }
        let mut sends = Vec::new();
        let old: Vec<String> = self.windows.iter().filter(|window| window.device == device && window.run != run && window.at.is_err()).map(|window| window.run.clone()).collect();
        for run in old {
            sends.extend(self.closed(&run));
        }
        if self.window(run).is_none() {
            if self.windows.len() >= WINDOWS {
                return Some(vec![(client, failed("Too many windows are connected with this computer."))]);
            }
            self.windows.push(Window { run: run.into(), device: device.into(), name: name.into(), here, at: Err(now), used: None, profiles: false, taken: BTreeSet::new(), told: Vec::new() });
        }
        let window = self.windows.iter_mut().find(|window| window.run == run)?;
        (window.at, window.here, window.name, window.told) = (Ok(client), here, name.into(), Vec::new());
        sends.push((client, Reply::Done));
        sends.extend(window.taken.iter().map(|there| (client, asks(vec!["taken".into(), there.to_string()], Vec::new()))));
        // It goes on with what it was asked over the connection before, and
        // hears again what it may not have heard.
        for call in self.calls.values_mut().filter(|call| call.run == run) {
            call.until = Some(now + if call.took { CARRIES } else { TAKES });
            if !call.took {
                sends.push((client, asks(call.words.clone(), call.who.clone())));
            }
        }
        self.changed = true;
        Some(sends)
    }

    /// What a window tells on its connection; none where it is nothing this
    /// Core knows.
    pub(super) fn told(&mut self, client: RawFd, words: &[&str], payload: Vec<u8>, now: Instant) -> Option<Sends> {
        let run = self.window_at(client)?.run.clone();
        let number = |word: &str| word.parse::<u32>().ok();
        match *words {
            // One of its pages, by its number there and the one it has here,
            // where the window knows it.
            ["page", there, known] => Some(self.page(client, &run, number(there)?, number(known)?, &payload)),
            // It told all it has: what it had before and did not tell is gone.
            ["all", ref there @ ..] => {
                let there: BTreeSet<u32> = there.iter().filter_map(|word| number(word)).collect();
                let gone: Vec<u32> = self.pages.iter().filter(|(_, page)| page.run == run && page.there != 0 && !there.contains(&page.there)).map(|(&n, _)| n).collect();
                self.changed |= !gone.is_empty();
                gone.iter().for_each(|number| drop(self.pages.remove(number)));
                if let Some(window) = self.window_at(client) {
                    window.taken.retain(|taken| there.contains(taken));
                }
                Some(Vec::new())
            }
            ["gone", there] => {
                let there = number(there)?;
                if let Some(window) = self.window_at(client) {
                    window.taken.remove(&there);
                }
                if let Some(number) = self.number_of(&run, there) {
                    self.pages.remove(&number);
                    self.changed = true;
                }
                Some(Vec::new())
            }
            // The person used that Terminal in it so many milliseconds ago, or
            // the window alone.
            ["claim", terminal, ago] => {
                let at = now.checked_sub(Duration::from_millis(ago.parse().ok()?)).unwrap_or(now);
                let window = self.window_at(client)?;
                window.used = window.used.max(Some(at));
                if let terminal @ 1.. = number(terminal)? {
                    let claim = self.claims.entry(terminal).or_default().entry(run).or_insert(at);
                    *claim = at.max(*claim);
                }
                Some(Vec::new())
            }
            ["knows", "profiles"] => {
                self.window_at(client)?.profiles = true;
                Some(Vec::new())
            }
            ["took", call] => {
                if let Some(call) = self.calls.get_mut(&number(call)?).filter(|call| call.run == run) {
                    (call.took, call.until) = (true, None);
                }
                Some(Vec::new())
            }
            ["answer", call, status] => Some(self.answered(&run, number(call)?, status == "0", payload)),
            // A page that another window shows comes to this one, or is to be
            // closed there.
            ["take", known] => Some(self.take(client, &run, number(known)?)),
            ["close", known] => Some(self.close(&run, number(known)?)),
            // It was closed, and its pages with it. It waits to hear that this
            // is known: its link to this computer ends with it.
            ["leaves"] => {
                let mut sends = self.closed(&run);
                sends.push((client, asks(vec!["left".into()], Vec::new())));
                Some(sends)
            }
            _ => None,
        }
    }

    /// The page with this number in the window of `run`.
    fn number_of(&self, run: &str, there: u32) -> Option<u32> {
        self.pages.iter().find(|(_, page)| page.run == run && page.there == there).map(|(&number, _)| number)
    }

    /// The number the page `there` of `run` has here from now on: the one it
    /// has there, unless another had it, or `known`, by which an agent may
    /// know it already.
    fn numbers(&mut self, run: &str, there: u32, known: u32) -> u32 {
        let mine = (run.to_owned(), there);
        let given = || self.given.iter().find(|(_, of)| **of == mine).map(|(&number, _)| number);
        if let Some(number) = self.number_of(run, there).or_else(given) {
            return number;
        }
        let free = |number: u32| number != 0 && !self.given.contains_key(&number);
        let number = [known, there].into_iter().find(|number| free(*number)).unwrap_or_else(|| self.given.keys().next_back().map_or(1, |last| last.saturating_add(1)));
        self.given.insert(number, mine);
        number
    }

    fn page(&mut self, client: RawFd, run: &str, there: u32, known: u32, row: &[u8]) -> Sends {
        let Some(row) = std::str::from_utf8(row).ok().and_then(J::parse) else { return Vec::new() };
        // One that another window took is that one's, until this one let go.
        if there == 0 || self.window_at(client).is_none_or(|window| window.taken.contains(&there)) {
            return Vec::new();
        }
        if self.moves.get(&known).is_some_and(|to| to == run) {
            return self.moved(known, run, there, row);
        }
        // One that opened anew in its own window, as in another profile, is
        // the same page here: an agent goes on with it by the number it knows.
        if known != 0 && self.number_of(run, there).is_none() && self.pages.get(&known).is_some_and(|page| page.run == run && page.there != 0) {
            self.given.insert(known, (run.to_owned(), there));
            if let Some(page) = self.pages.get_mut(&known) {
                page.there = there;
            }
        }
        let number = self.numbers(run, there, known);
        let terminal = row.num("terminal").unwrap_or_default() as u32;
        let full = self.pages.values().filter(|page| page.run == run).count() >= PAGES;
        if let Some(page) = self.pages.get_mut(&number) {
            self.changed |= page.row != row;
            (page.there, page.row, page.terminal) = (there, row, terminal);
        } else if full {
            return Vec::new();
        } else {
            let used = self.used();
            self.listed.remove(&number);
            self.pages.insert(number, Page { run: run.into(), there, row, terminal, used });
            self.changed = true;
        }
        if number == known { Vec::new() } else { vec![(client, asks(vec!["number".into(), there.to_string(), number.to_string()], Vec::new()))] }
    }

    /// The window of `run` asks for page `number`, which another one shows: it
    /// opens it at its address, and has it once it says so.
    fn take(&mut self, client: RawFd, run: &str, number: u32) -> Sends {
        let Some(page) = self.pages.get(&number).filter(|page| page.run != run) else { return Vec::new() };
        let row = page.row.text().into_bytes();
        self.moves.insert(number, run.to_owned());
        vec![(client, asks(vec!["open".into(), number.to_string()], row))]
    }

    /// A person closed page `number` in the window of `run`, where it is a tab
    /// that says that another one shows it: that one lets go of it, once it is
    /// back where it is away.
    fn close(&mut self, run: &str, number: u32) -> Sends {
        if self.pages.get(&number).is_none_or(|page| page.run == run) {
            return Vec::new();
        }
        self.moves.remove(&number);
        self.changed = true;
        self.pages.remove(&number).map(|page| self.lets_go(&page.run, page.there)).unwrap_or_default()
    }

    /// Has a window let go of a page of its own, by its number there.
    fn lets_go(&mut self, run: &str, there: u32) -> Sends {
        let Some(window) = self.windows.iter_mut().find(|window| window.run == run) else { return Vec::new() };
        window.taken.insert(there);
        window.at.map(|client| (client, asks(vec!["taken".into(), there.to_string()], Vec::new()))).into_iter().collect()
    }

    /// Page `number` is that of `run` from now on, and the window that had it
    /// lets go of it.
    fn moved(&mut self, number: u32, run: &str, there: u32, row: J) -> Sends {
        self.moves.remove(&number);
        let Some(page) = self.pages.get_mut(&number) else { return Vec::new() };
        let (before, old) = (std::mem::replace(&mut page.run, run.to_owned()), std::mem::replace(&mut page.there, there));
        page.row = row;
        self.given.insert(number, (run.to_owned(), there));
        self.changed = true;
        self.lets_go(&before, old)
    }

    /// The window an agent's page opens in: the one in which the person used
    /// its Terminal last, else the one they used last at all.
    fn window_for(&self, caller: u32) -> Option<&Window> {
        let there = || self.windows.iter().filter(|window| window.at.is_ok());
        let claims = self.claims.get(&caller);
        let claimed = there().filter_map(|window| Some((claims?.get(&window.run)?, window))).max_by_key(|(at, _)| **at);
        // Where nobody used any, the one of a person who came from elsewhere.
        claimed.map(|(_, window)| window).or_else(|| there().max_by_key(|window| (window.used, !window.here)))
    }

    /// The window that has page `number`, and the number of it there.
    fn window_with(&self, number: u32) -> Option<(&Window, u32)> {
        let (run, there) = match self.pages.get(&number) {
            Some(page) => (&page.run, page.there),
            None => self.given.get(&number).filter(|_| self.listed.contains(&number)).map(|(run, there)| (run, *there))?,
        };
        Some((self.window(run)?, there))
    }

    /// The window that `current` is in for the agent in Terminal `caller`:
    /// that of the page it opened and used last, or where it would open one.
    fn current(&self, caller: u32) -> Option<&Window> {
        let own = self.pages.values().filter(|page| page.terminal == caller).max_by_key(|page| page.used);
        own.and_then(|page| self.window(&page.run)).or_else(|| self.window_for(caller))
    }

    /// Asks the window of `run` for the agent in Terminal `caller`, which is
    /// `who`.
    fn asks(&mut self, asker: RawFd, (caller, who): (u32, &[u8]), run: &str, what: Asks, args: &[String], now: Instant) -> Sends {
        let Some((at, knows)) = self.window(run).map(|window| (window.at, window.profiles)) else { return Vec::new() };
        // One of before shows everything in one profile to every agent.
        if !knows && !who.is_empty() && !Asker::read(who).is_some_and(|who| who.may(DEFAULT)) {
            return match what {
                Asks::Rows(list) => self.rows(list, run, Some(b"[]")),
                _ => vec![(asker, failed(BEFORE))],
            };
        }
        let id = self.next();
        let words: Vec<String> = ["asks".to_owned(), id.to_string(), caller.to_string()].into_iter().chain(args.iter().cloned()).collect();
        // One whose connection just ended hears it over its next.
        let until = at.map_or_else(|since| since + RETURNS, |_| now + TAKES);
        self.calls.insert(id, Call { asker, caller, run: run.into(), asks: what, words: words.clone(), who: who.to_vec(), took: false, until: Some(until) });
        at.map(|client| (client, asks(words, who.to_vec()))).into_iter().collect()
    }

    /// What the agent in Terminal `caller` asks with `moonship browser`: `who`
    /// says which one it is, and what of the browser is open to it.
    pub(super) fn command(&mut self, asker: RawFd, (caller, who): (u32, &[u8]), args: &[String], now: Instant) -> Sends {
        if args.iter().map(|arg| arg.len() + 1).sum::<usize>() as u64 > LIMIT {
            return vec![(asker, failed("browser command too long"))];
        }
        if self.returns.is_some_and(|until| now < until) {
            self.waiting.push((asker, caller, args.to_vec(), who.to_vec()));
            return Vec::new();
        }
        let here = self.windows.iter().any(|window| window.here && window.at.is_ok());
        let nobody = || match args {
            [open, .., url] if open == "open" => format!("{NOBODY} that could show it. Tell the person the address: {url}"),
            _ => format!("{NOBODY}."),
        };
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        match words.as_slice() {
            ["list"] if !self.windows.is_empty() => self.list(asker, (caller, who), now),
            ["open", ..] => match self.window_for(caller).or_else(|| self.windows.iter().find(|window| !window.gone(now))).map(|window| window.run.clone()) {
                Some(run) => self.asks(asker, (caller, who), &run, Asks::Open, args, now),
                None => unknown(here, asker, nobody()),
            },
            [_, number, ..] if let Ok(number) = number.parse::<u32>() => {
                let Some((window, there)) = self.window_with(number) else {
                    return unknown(here, asker, if self.windows.is_empty() { nobody() } else { NO_PAGE.into() });
                };
                if window.gone(now) {
                    return vec![(asker, failed(window.away()))];
                }
                let (run, there) = (window.run.clone(), there.to_string());
                let used = self.used();
                if let Some(page) = self.pages.get_mut(&number).filter(|page| page.terminal == caller) {
                    page.used = used;
                }
                let args: Vec<String> = args.iter().enumerate().map(|(at, arg)| if at == 1 { there.clone() } else { arg.clone() }).collect();
                self.asks(asker, (caller, who), &run, Asks::Page(number), &args, now)
            }
            _ => match self.current(caller) {
                Some(window) if window.gone(now) => vec![(asker, failed(window.away()))],
                Some(window) => {
                    let run = window.run.clone();
                    self.asks(asker, (caller, who), &run, Asks::Other, args, now)
                }
                None => unknown(here, asker, nobody()),
            },
        }
    }

    /// Whether a window can take a page, and which: the public word that says
    /// nothing of its pages.
    pub(super) fn status(&self, caller: Option<u32>) -> Reply {
        let window = match caller {
            Some(caller) => self.window_for(caller),
            None => self.windows.iter().find(|window| window.at.is_ok()),
        };
        match window.map(Window::place) {
            Some(None) => Reply::Text { text: "available\n".into() },
            Some(Some(name)) => Reply::Text { text: format!("available\nA page opens in the window on {name}.\n") },
            None => asks(vec!["else".into()], format!("{NOBODY}.").into_bytes()),
        }
    }

    fn list(&mut self, asker: RawFd, (caller, who): (u32, &[u8]), now: Instant) -> Sends {
        let current = self.current(caller).map(|window| window.run.clone());
        let runs: Vec<String> = self.windows.iter().filter(|window| window.at.is_ok()).map(|window| window.run.clone()).collect();
        // Of a window that is away, what it told last.
        let away: Vec<(u32, String)> = self.pages.iter().filter(|(_, page)| !runs.contains(&page.run)).map(|(&number, page)| (number, self.kept_row(number, page, who))).collect();
        let id = self.next();
        self.lists.insert(id, Listing { asker, current, waits: runs.len(), rows: away, who: who.to_vec() });
        let sends: Sends = runs.iter().flat_map(|run| self.asks(asker, (caller, who), run, Asks::Rows(id), &["list".into()], now)).collect();
        if runs.is_empty() { self.listed(id) } else { sends }
    }

    /// What a window that is away told of a page last, as `who` may read it.
    fn kept_row(&self, number: u32, page: &Page, who: &[u8]) -> String {
        let name = self.window(&page.run).map_or("", |window| window.name.as_str());
        let told = |key: &str| J::from(page.row.str(key).unwrap_or_default());
        let row = J::obj().with("page", u64::from(number)).with("terminal", u64::from(page.terminal)).with("title", told("title")).with("url", told("url"));
        let mut row = row.with("selected", false).with("current", false).with("visible", false);
        if let Some(who) = Asker::read(who) {
            row = who.row(row.with("in", page.row.str("profile").unwrap_or(DEFAULT)));
        }
        row.with("window", name).with("away", true).text()
    }

    /// The list whose last window answered is told.
    fn listed(&mut self, id: u32) -> Sends {
        let Some(mut list) = self.lists.remove(&id) else { return Vec::new() };
        list.rows.sort_by_key(|(number, _)| *number);
        let rows: Vec<String> = list.rows.into_iter().map(|(_, row)| row).collect();
        printed(list.asker, format!("[{}]", rows.join(",")).into_bytes())
    }

    /// The rows of one window, as it told them for the list `id`, or none.
    fn rows(&mut self, id: u32, run: &str, told: Option<&[u8]>) -> Sends {
        let mut rows = Vec::new();
        match told.map(|told| std::str::from_utf8(told).ok().and_then(J::parse)) {
            Some(Some(J::Arr(told))) => {
                let place = self.window(run).and_then(Window::place).map(str::to_owned);
                let current = self.lists.get(&id).is_some_and(|list| list.current.as_deref() == Some(run));
                for mut row in told {
                    let there = row.num("page").unwrap_or_default() as u32;
                    if there == 0 || self.window(run).is_some_and(|window| window.taken.contains(&there)) {
                        continue;
                    }
                    let number = self.numbers(run, there, 0);
                    if !self.pages.contains_key(&number) {
                        self.listed.insert(number);
                    }
                    row.set("page", u64::from(number));
                    if !current && row.get("current").is_some() {
                        row.set("current", false);
                    }
                    if let Some(name) = &place {
                        row.set("window", name.as_str());
                    }
                    rows.push((number, row.text()));
                }
            }
            // It went away meanwhile, or said nothing that reads.
            _ => {
                let who = self.lists.get(&id).map_or(&[][..], |list| &list.who);
                rows.extend(self.pages.iter().filter(|(_, page)| page.run == run).map(|(&number, page)| (number, self.kept_row(number, page, who))));
            }
        }
        let Some(list) = self.lists.get_mut(&id) else { return Vec::new() };
        list.rows.extend(rows);
        list.waits = list.waits.saturating_sub(1);
        if list.waits == 0 { self.listed(id) } else { Vec::new() }
    }

    /// A window answered call `id`.
    fn answered(&mut self, run: &str, id: u32, well: bool, told: Vec<u8>) -> Sends {
        if self.calls.get(&id).is_none_or(|call| call.run != run) {
            return Vec::new();
        }
        let Some(call) = self.calls.remove(&id) else { return Vec::new() };
        if let Asks::Rows(list) = call.asks {
            return self.rows(list, run, well.then_some(&told));
        }
        if !well {
            let reason = String::from_utf8_lossy(&told).into_owned();
            return vec![(call.asker, failed(reason))];
        }
        if call.asks == Asks::Open
            && let Some(there) = std::str::from_utf8(&told).ok().and_then(|told| told.trim().parse::<u32>().ok())
        {
            let number = self.numbers(run, there, 0);
            let used = self.used();
            let page = self.pages.entry(number).or_insert_with(|| Page { run: run.into(), there, row: J::obj(), terminal: call.caller, used });
            page.used = used;
            let mut sends = vec![(call.asker, Reply::Output { bytes: format!("{number}\n").into_bytes() })];
            // Said beside the number, which is all that is printed.
            sends.extend(self.window(run).and_then(Window::place).map(|name| (call.asker, Reply::Text { text: name.into() })));
            sends.push((call.asker, Reply::Exited { status: 0 }));
            return sends;
        }
        let told = match call.asks {
            Asks::Page(number) => self.renumbered(number, told),
            _ => told,
        };
        printed(call.asker, told)
    }

    /// What is told of a page names it by the number it has here.
    fn renumbered(&self, number: u32, told: Vec<u8>) -> Vec<u8> {
        let there = self.given.get(&number).map_or(number, |(_, there)| *there);
        if there == number || !told.starts_with(b"{") {
            return told;
        }
        match std::str::from_utf8(&told).ok().and_then(J::parse) {
            Some(mut row) if row.num("page") == Some(f64::from(there)) => {
                row.set("page", u64::from(number));
                row.text().into_bytes()
            }
            _ => told,
        }
    }

    /// A window has more to answer than its connection should carry: it goes
    /// to the one who asked over one of its own.
    pub(super) fn carries(&mut self, id: u32) -> Option<RawFd> {
        self.calls.get(&id).filter(|call| matches!(call.asks, Asks::Page(_) | Asks::Other))?;
        self.calls.remove(&id).map(|call| call.asker)
    }

    /// The connection `client` ended: that of a window, or of one who asked.
    pub(super) fn left(&mut self, client: RawFd, now: Instant) -> Sends {
        self.waiting.retain(|(asker, ..)| *asker != client);
        self.calls.retain(|_, call| call.asker != client);
        self.lists.retain(|_, list| list.asker != client);
        let Some(window) = self.window_at(client) else { return Vec::new() };
        let run = window.run.clone();
        if window.here {
            return self.closed(&run);
        }
        window.at = Err(now);
        self.changed = true;
        for call in self.calls.values_mut().filter(|call| call.run == run) {
            call.until = Some(now + RETURNS);
        }
        Vec::new()
    }

    /// Whoever asked the window of `run` hears that it is away.
    fn went(&mut self, run: &str) -> Sends {
        let Some(away) = self.window(run).map(Window::away) else { return Vec::new() };
        let calls: Vec<u32> = self.calls.iter().filter(|(_, call)| call.run == run).map(|(&id, _)| id).collect();
        let mut sends = Vec::new();
        for id in calls {
            let Some(call) = self.calls.remove(&id) else { continue };
            match call.asks {
                Asks::Rows(list) => sends.extend(self.rows(list, run, None)),
                Asks::Open => sends.push((call.asker, failed(format!("{away} Look with moonship browser list whether the page opened.")))),
                Asks::Page(_) | Asks::Other => sends.push((call.asker, failed(away.clone()))),
            }
        }
        sends
    }

    /// The window of `run` is no more, and its pages are gone with it.
    fn closed(&mut self, run: &str) -> Sends {
        let calls: Vec<u32> = self.calls.iter().filter(|(_, call)| call.run == run).map(|(&id, _)| id).collect();
        self.pages.retain(|_, page| page.run != run);
        let mut sends = Vec::new();
        for id in calls {
            let Some(call) = self.calls.remove(&id) else { continue };
            match call.asks {
                Asks::Rows(list) => sends.extend(self.rows(list, run, Some(b"[]"))),
                _ => sends.push((call.asker, failed("The window was closed, and its pages with it."))),
            }
        }
        self.windows.retain(|window| window.run != run);
        for claims in self.claims.values_mut() {
            claims.remove(run);
        }
        self.moves.retain(|_, to| to != run);
        self.changed = true;
        sends
    }

    /// When it is to be looked again whether a window is there.
    pub(super) fn due(&self) -> Option<Instant> {
        let returns = self.returns.filter(|_| !self.waiting.is_empty());
        let away = self.windows.iter().filter_map(|window| window.at.err()).map(|since| since + KEPT);
        self.calls.values().filter_map(|call| call.until).chain(returns).chain(away).min()
    }

    pub(super) fn late(&mut self, now: Instant) -> Sends {
        let mut sends = Vec::new();
        if self.returns.is_some_and(|until| now >= until) {
            self.returns = None;
            for (asker, caller, args, who) in std::mem::take(&mut self.waiting) {
                sends.extend(self.command(asker, (caller, &who), &args, now));
            }
        }
        // One that does not say that it was asked is as good as away: its
        // connection will be seen to end.
        let late: BTreeSet<String> = self.calls.values().filter(|call| call.until.is_some_and(|until| now >= until)).map(|call| call.run.clone()).collect();
        for run in late {
            sends.extend(self.went(&run));
        }
        let over: Vec<String> = self.windows.iter().filter(|window| window.at.is_err_and(|since| now >= since + KEPT)).map(|window| window.run.clone()).collect();
        for run in over {
            sends.extend(self.closed(&run));
        }
        sends
    }

    /// Before the next version of this Core takes over, which begins with no
    /// window: who still waits hears so.
    pub(super) fn ends(&mut self) -> (Sends, Vec<RawFd>) {
        let askers: BTreeSet<RawFd> = self.calls.values().map(|call| call.asker).chain(self.waiting.iter().map(|(asker, ..)| *asker)).collect();
        let windows = self.windows.iter().filter_map(|window| window.at.ok()).collect();
        *self = Pages::default();
        (askers.into_iter().map(|asker| (asker, failed("Moonship was updated on this computer meanwhile. Try again."))).collect(), windows)
    }

    /// What each window is to hear of the pages that others show, where that
    /// is not what it heard last. One that is `behind` hears it later.
    pub(super) fn elsewhere(&mut self, behind: impl Fn(RawFd) -> bool) -> Sends {
        if !std::mem::take(&mut self.changed) {
            return Vec::new();
        }
        let told = |run: &str| {
            let rows = self.pages.iter().filter(|(_, page)| page.run != run && !page.row.flag("private"));
            let rows = rows.filter_map(|(&number, page)| {
                let window = self.window(&page.run)?;
                let word = |key: &str| J::from(page.row.str(key).unwrap_or_default());
                let row = J::obj().with("page", u64::from(number)).with("terminal", u64::from(page.terminal)).with("title", word("title")).with("url", word("url")).with("workspace", word("workspace"));
                Some(row.with("profile", word("profile")).with("typed", page.row.flag("typed")).with("window", window.name.as_str()).with("here", window.here).with("away", window.at.is_err()))
            });
            J::Arr(rows.collect()).text().into_bytes()
        };
        let (late, ready): (Vec<&Window>, Vec<&Window>) = self.windows.iter().filter(|window| window.at.is_ok()).partition(|window| window.at.is_ok_and(&behind));
        let late = !late.is_empty();
        let news: Vec<(String, Vec<u8>)> = ready.into_iter().map(|window| (window.run.clone(), told(&window.run))).collect();
        self.changed = late;
        let mut sends = Vec::new();
        for (run, told) in news {
            if let Some(window) = self.windows.iter_mut().find(|window| window.run == run && window.told != told && !(window.told.is_empty() && told == b"[]"))
                && let Ok(client) = window.at
            {
                window.told.clone_from(&told);
                sends.push((client, asks(vec!["pages".into()], told)));
            }
        }
        sends
    }

    /// Forgets who used the Terminals that are no more.
    pub(super) fn only(&mut self, live: impl Fn(u32) -> bool) {
        self.claims.retain(|terminal, _| live(*terminal));
    }
}

impl Core {
    /// `Request::Browser` from `client`. What a window tells is a person's to
    /// say, by the table; it is answered as it begins, and never after that.
    pub(super) fn browser(&mut self, client: RawFd, words: &[String], payload: Vec<u8>) -> Option<Reply> {
        let now = Instant::now();
        let said: Vec<&str> = words.iter().map(String::as_str).collect();
        let sends = match said.as_slice() {
            ["do", claimed, args @ ..] => {
                let caller = self.who_asks(client).terminal();
                // A liveness check: it loads nothing, and tells no page.
                if *args == ["status"] {
                    return Some(self.pages.status(caller));
                }
                match caller.filter(|id| *claimed == "0" || *claimed == id.to_string()) {
                    Some(caller) => self.pages.command(client, (caller, self.who_asks_for_pages(caller).as_bytes()), &words[2..], now),
                    None => vec![(client, failed(FOREIGN))],
                }
            }
            ["window", told @ ..] => {
                let live: BTreeSet<u32> = self.terminals.keys().copied().collect();
                self.pages.only(|id| live.contains(&id));
                match self.pages.begins(client, told, now) {
                    Some(sends) => sends,
                    None => return Some(failed("malformed request")),
                }
            }
            ["carries", call] => return self.carries(client, call),
            told => match self.pages.told(client, told, payload, now) {
                Some(sends) => sends,
                // A window of a later Moonship may tell more than this Core
                // knows; anyone else is told so.
                None if self.pages.keeps(client) => Vec::new(),
                None => return Some(failed("malformed request")),
            },
        };
        self.tell_windows(sends);
        None
    }

    /// Who asks for a page in Terminal `id`, and what of the browser here is
    /// theirs: said to the window along with what is asked.
    fn who_asks_for_pages(&self, id: u32) -> String {
        let root = self.layout.workspaces.get(&id).and_then(|workspace| self.projects.root(workspace)).unwrap_or_default();
        let key = self.account(id);
        let title = key.as_ref().and_then(|key| crate::profiles::read().known(key)).map(|profile| profile.title()).unwrap_or_default();
        Asker::of(&Profiles::load(), key.as_deref(), &title, root).told()
    }

    /// The account of the agent that asks in Terminal `id`: its own, or that
    /// of the one that opened it, as an agent opens a shell. None where a
    /// person has it, and empty where nobody knows which.
    fn account(&self, id: u32) -> Option<String> {
        let mut at = Some(id);
        // No Terminal is opened by one of its own.
        for _ in 0..=self.terminals.len() {
            let id = at?;
            if let Some(t) = self.terminals.get(&id)
                && (t.typed.agent.is_some() || agent(id, t, &self.layout).is_some())
            {
                let profile = self.layout.profile(id);
                if !profile.is_empty() {
                    return Some(profile.to_owned());
                }
                let named = agent(id, t, &self.layout).and_then(|agent| crate::agents::Agent::offered(&agent.app)).or(t.typed.agent);
                return Some(named.map(|agent| agent.name().to_owned()).unwrap_or_default());
            }
            at = self.layout.opener(id);
        }
        None
    }

    fn tell_windows(&mut self, sends: Sends) {
        for (client, reply) in sends {
            self.send(client, &reply);
        }
        self.look_at_windows();
    }

    fn look_at_windows(&mut self) {
        if let Some(due) = self.pages.due() {
            let after = due.saturating_duration_since(Instant::now()).max(Duration::from_millis(20));
            let _ = self.kq.after(TIMER, after);
        }
    }

    pub(super) fn window_timer(&mut self) {
        let sends = self.pages.late(Instant::now());
        self.tell_windows(sends);
    }

    /// A client is gone: a window's, or one who asked of a page.
    pub(super) fn window_gone(&mut self, client: RawFd) {
        let sends = self.pages.left(client, Instant::now());
        self.tell_windows(sends);
    }

    /// Tells the windows which pages others show, where that changed.
    pub(super) fn tell_elsewhere(&mut self) {
        let clients = &self.clients;
        let sends = self.pages.elsewhere(|client| clients.get(&client).is_none_or(|client| !client.outbox.is_empty()));
        for (client, reply) in sends {
            self.send(client, &reply);
        }
    }

    /// Every window begins anew with the next Core.
    pub(super) fn leave_windows(&mut self) {
        let (sends, windows) = self.pages.ends();
        for (client, reply) in sends {
            self.send(client, &reply);
        }
        for client in windows {
            self.drop_client(client);
        }
    }

    /// A large answer comes on a connection of its own, and goes to the one
    /// who asked on a thread of its own: this loop has the keys to pass on.
    fn carries(&mut self, client: RawFd, call: &str) -> Option<Reply> {
        let refused = || Some(failed("Nobody waits for that answer any more."));
        let Some(asker) = call.parse().ok().and_then(|call| self.pages.carries(call)) else { return refused() };
        let (Some(from), Some(to)) = (self.clients.get(&client), self.clients.get(&asker)) else { return refused() };
        let (Ok(mut from_stream), Ok(mut to_stream)) = (from.stream.try_clone(), to.stream.try_clone()) else { return refused() };
        let (came, owed) = (from.inbox.as_slice().to_vec(), to.outbox.as_slice().to_vec());
        self.drop_client(client);
        self.drop_client(asker);
        let _ = std::thread::Builder::new().name("page".into()).spawn(move || {
            for stream in [&from_stream, &to_stream] {
                let _ = stream.set_nonblocking(false);
                let _ = stream.reads_within(Some(CARRIES));
                let _ = stream.writes_within(Some(CARRIES));
            }
            let mut from = io::Cursor::new(came).chain(&mut from_stream);
            let _ = to_stream.write_all(&owed).and_then(|()| carry(&mut from, &mut to_stream));
        });
        None
    }
}

/// How long a large answer may stand still on its way.
const CARRIES: Duration = Duration::from_secs(40);
/// What an agent is told that may not use Default, where the window knows
/// nothing of that yet.
const BEFORE: &str = "The window is of an earlier Moonship, which does not know which browser profiles are open to you. Ask the user to restart Moonship there, then try again.";

/// Passes a large answer on, `part` by `part` until its `end`. What breaks
/// off has no end, and whoever asked says so.
fn carry(from: &mut impl Read, to: &mut impl Write) -> io::Result<()> {
    loop {
        let Some(Request::Browser { words, payload }) = Request::decode(&wire::receive(from, wire::MAX_FRAME)?) else { return Err(io::ErrorKind::InvalidData.into()) };
        match words.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
            ["part"] => {
                to.write_all(&wire::output_head(payload.len()))?;
                to.write_all(&payload)?;
            }
            ["end"] => return to.write_all(&Reply::Exited { status: 0 }.encode()),
            _ => return Err(io::ErrorKind::InvalidData.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The connections of the window on this computer, of one on another, and
    /// of an agent's command.
    const HERE: RawFd = 10;
    const MACBOOK: RawFd = 11;
    const AGENT: RawFd = 20;

    struct Lab {
        pages: Pages,
        now: Instant,
    }

    impl Lab {
        fn new() -> Lab {
            Lab { pages: Pages::default(), now: Instant::now() }
        }

        fn both() -> Lab {
            let mut lab = Lab::new();
            lab.here();
            lab.macbook(MACBOOK);
            lab
        }

        fn here(&mut self) {
            self.pages.begins(HERE, &["run-h", "dev-h", "studio", "here"], self.now).unwrap();
        }

        fn macbook(&mut self, client: RawFd) -> Vec<(RawFd, Reply)> {
            self.pages.begins(client, &["run-m", "dev-m", "MacBook", "over"], self.now).unwrap()
        }

        fn told(&mut self, client: RawFd, words: &[&str], payload: &str) -> Vec<(RawFd, Reply)> {
            self.pages.told(client, words, payload.as_bytes().to_vec(), self.now).expect("words the Core knows")
        }

        fn command(&mut self, caller: u32, args: &[&str]) -> Vec<(RawFd, Reply)> {
            self.command_of(b"", caller, args)
        }

        fn command_of(&mut self, who: &[u8], caller: u32, args: &[&str]) -> Vec<(RawFd, Reply)> {
            let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
            self.pages.command(AGENT, (caller, who), &args, self.now)
        }

        /// The one window that is asked, and what: the words after the call's
        /// number, which `answer` takes.
        fn asked(&mut self, caller: u32, args: &[&str]) -> (RawFd, String, String) {
            let sends = self.command(caller, args);
            let [(client, Reply::Browser { words, .. })] = sends.as_slice() else { panic!("{sends:?}") };
            assert_eq!((words[0].as_str(), words[2].as_str()), ("asks", caller.to_string().as_str()));
            (*client, words[1].clone(), words[3..].join(" "))
        }

        /// What the agent reads of the window's answer.
        fn answer(&mut self, client: RawFd, call: &str, told: &str) -> String {
            let sends = self.told(client, &["answer", call, "0"], told);
            read(&sends)
        }

        fn after(&mut self, time: Duration) -> Vec<(RawFd, Reply)> {
            self.now += time;
            self.pages.late(self.now)
        }
    }

    fn read(sends: &[(RawFd, Reply)]) -> String {
        let mut said = String::new();
        for (client, reply) in sends {
            assert_eq!(*client, AGENT);
            match reply {
                Reply::Output { bytes } => said += std::str::from_utf8(bytes).unwrap(),
                Reply::Text { text } => said += &format!("({text})"),
                Reply::Exited { status: 0 } => said += "|",
                Reply::Failed { reason } => said += &format!("failed: {reason}"),
                Reply::Browser { words, payload } if *words == ["else"] => said += &format!("else: {}", String::from_utf8_lossy(payload)),
                other => panic!("{other:?}"),
            }
        }
        said
    }

    const AWAY: &str = "failed: The window on MacBook is away. The page is still open there; it answers again once the computer is back.";

    #[test]
    fn a_page_opens_where_the_person_used_that_terminal_last() {
        let mut lab = Lab::both();
        // Nobody used any window yet: whoever came from elsewhere is a person.
        assert_eq!(lab.asked(7, &["open", "http://localhost:3000/"]).0, MACBOOK);
        // Used last at all, and then this Terminal elsewhere.
        lab.told(MACBOOK, &["claim", "0", "0"], "");
        lab.now += Duration::from_secs(1);
        lab.told(HERE, &["claim", "8", "0"], "");
        assert_eq!(lab.asked(7, &["open", "http://localhost:3000/"]).0, HERE);
        lab.told(MACBOOK, &["claim", "7", "0"], "");
        assert_eq!(lab.asked(7, &["open", "http://localhost:3000/"]).0, MACBOOK);
        assert_eq!(lab.asked(8, &["open", "http://localhost:3000/"]).0, HERE);
        // What a window tells late, as its way was cut, was earlier.
        lab.now += Duration::from_secs(60);
        lab.told(HERE, &["claim", "7", "90000"], "");
        assert_eq!(lab.asked(7, &["open", "http://localhost:3000/"]).0, MACBOOK);
        lab.told(HERE, &["claim", "7", "10"], "");
        assert_eq!(lab.asked(7, &["open", "http://localhost:3000/"]).0, HERE);
        // One that is away opens none: the one before it does.
        lab.told(MACBOOK, &["claim", "7", "0"], "");
        lab.pages.left(MACBOOK, lab.now);
        assert_eq!(lab.asked(7, &["open", "http://localhost:3000/"]).0, HERE);
    }

    #[test]
    fn a_page_has_one_number_for_all_whatever_it_has_in_its_window() {
        let mut lab = Lab::both();
        lab.told(HERE, &["page", "3", "0"], r#"{"title":"Docs","url":"https://example.com/","terminal":0}"#);
        lab.told(MACBOOK, &["claim", "7", "0"], "");
        let (client, call, words) = lab.asked(7, &["open", "--background", "http://localhost:3000/"]);
        assert_eq!((client, words.as_str()), (MACBOOK, "open --background http://localhost:3000/"));
        lab.told(MACBOOK, &["took", &call], "");
        // The window there counts its own pages, and has a third as well.
        let numbered = lab.told(MACBOOK, &["page", "3", "0"], r#"{"title":"","url":"http://localhost:3000/","terminal":7}"#);
        assert_eq!(numbered, [(MACBOOK, asks(vec!["number".into(), "3".into(), "4".into()], Vec::new()))]);
        assert_eq!(lab.answer(MACBOOK, &call, "3\n"), "4\n(MacBook)|");
        // By that number it is asked for there, and told of by it.
        let (client, call, words) = lab.asked(7, &["feedback", "4"]);
        assert_eq!((client, words.as_str()), (MACBOOK, "feedback 3"));
        assert_eq!(lab.answer(MACBOOK, &call, r#"{"page":3,"note":"here"}"#), r#"{"page":4,"note":"here"}|"#);
        let (client, call, words) = lab.asked(7, &["text", "3"]);
        assert_eq!((client, words.as_str()), (HERE, "text 3"));
        assert_eq!(lab.answer(HERE, &call, "Docs\n"), "Docs\n|");
        // What an answer says of any other page stays as it is.
        let (_, call, _) = lab.asked(7, &["eval", "4", "x"]);
        assert_eq!(lab.answer(MACBOOK, &call, r#"{"page":9}"#), r#"{"page":9}|"#);
        // No number is given twice, also once its page is gone.
        lab.told(MACBOOK, &["gone", "3"], "");
        lab.told(HERE, &["page", "4", "0"], r#"{"title":"","url":"https://example.com/b","terminal":0}"#);
        assert_eq!(read(&lab.command(7, &["text", "4"])), "failed: No such page. Use browser list for open pages.");
        assert_eq!(lab.asked(7, &["text", "5"]).2, "text 4");
        // Nor one that never was.
        assert_eq!(read(&lab.command(7, &["text", "99"])), "failed: No such page. Use browser list for open pages.");
    }

    /// The person has it in another profile now: an agent goes on with it by
    /// the number it knows.
    #[test]
    fn a_page_that_opened_anew_in_its_window_keeps_its_number() {
        let mut lab = Lab::both();
        let row = r#"{"title":"Docs","url":"https://example.com/","terminal":7}"#;
        lab.told(HERE, &["page", "3", "0"], row);
        assert_eq!(lab.told(HERE, &["page", "8", "3"], row), []);
        lab.told(HERE, &["gone", "3"], "");
        assert_eq!(lab.asked(7, &["text", "3"]).2, "text 8");
        assert_eq!(read(&lab.command(7, &["text", "8"])), "failed: No such page. Use browser list for open pages.");
        // Another window's page is another one, whatever that calls it.
        lab.told(MACBOOK, &["page", "9", "3"], row);
        assert_eq!((lab.asked(7, &["text", "3"]).0, lab.asked(7, &["text", "9"]).0), (HERE, MACBOOK));
    }

    #[test]
    fn a_list_has_the_pages_of_every_window_with_the_one_that_is_the_agents() {
        let mut lab = Lab::both();
        lab.told(HERE, &["page", "1", "0"], r#"{"title":"Docs","url":"https://example.com/","terminal":0}"#);
        lab.told(MACBOOK, &["page", "1", "0"], r#"{"title":"App","url":"http://localhost:3000/","terminal":7}"#);
        let sends = lab.command(7, &["list"]);
        let calls: Vec<(RawFd, String)> = sends.iter().map(|(client, reply)| match reply {
            Reply::Browser { words, .. } if words[3..] == ["list"] => (*client, words[1].clone()),
            other => panic!("{other:?}"),
        }).collect();
        assert_eq!(calls.iter().map(|(client, _)| *client).collect::<Vec<_>>(), [HERE, MACBOOK]);
        // Each has a current one of its own: the agent's is the one it opened.
        assert_eq!(lab.answer(HERE, &calls[0].1, r#"[{"page":1,"terminal":0,"title":"Docs","current":true}]"#), "");
        let listed = lab.answer(MACBOOK, &calls[1].1, r#"[{"page":1,"terminal":7,"title":"App","current":true}]"#);
        assert_eq!(listed, r#"[{"page":1,"terminal":0,"title":"Docs","current":false},{"page":2,"terminal":7,"title":"App","current":true,"window":"MacBook"}]|"#);
        // That is the one it means by it.
        assert_eq!(lab.asked(7, &["text", "current"]).0, MACBOOK);
        // One that is away stays in the list, and says so.
        lab.pages.left(MACBOOK, lab.now);
        let sends = lab.command(7, &["list"]);
        let [(HERE, Reply::Browser { words, .. })] = sends.as_slice() else { panic!("{sends:?}") };
        let call = words[1].clone();
        let listed = lab.answer(HERE, &call, r#"[{"page":1,"terminal":0,"title":"Docs","current":true}]"#);
        assert!(listed.contains(r#"{"page":2,"terminal":7,"title":"App","url":"http://localhost:3000/","selected":false,"current":false,"visible":false,"window":"MacBook","away":true}"#), "{listed}");
        lab.after(RETURNS);
        assert_eq!(read(&lab.command(7, &["text", "current"])), AWAY);
    }

    /// The window hears who asks, and which profiles are open to that one, also
    /// where it is asked again. What this Core tells itself holds to it too,
    /// and a window that knows nothing of it is not asked.
    #[test]
    fn who_asks_goes_along_and_a_window_that_is_away_tells_no_more_than_one_that_is_there() {
        let mut lab = Lab::both();
        let mut profiles = Profiles::read("");
        let work = profiles.add("Work").unwrap();
        profiles.set_agents(&work, crate::app::browser_profiles::Agents::Only(Vec::new()));
        let who = Asker::of(&profiles, Some("codex"), "Codex", "").told().into_bytes();
        lab.told(MACBOOK, &["knows", "profiles"], "");
        lab.told(MACBOOK, &["page", "1", "0"], &format!(r#"{{"title":"Balance","url":"https://example.com/","terminal":0,"profile":"{work}"}}"#));
        lab.told(MACBOOK, &["page", "2", "0"], r#"{"title":"App","url":"http://localhost:3000/","terminal":7,"profile":"default"}"#);
        let sends = lab.command_of(&who, 7, &["text", "1"]);
        let [(MACBOOK, Reply::Browser { words, payload })] = sends.as_slice() else { panic!("{sends:?}") };
        assert_eq!((words[3..].join(" ").as_str(), payload), ("text 1", &who));
        lab.pages.left(MACBOOK, lab.now);
        let again = lab.macbook(12);
        assert!(matches!(again.as_slice(), [(12, Reply::Done), (12, Reply::Browser { payload, .. })] if *payload == who), "{again:?}");
        lab.pages.left(12, lab.now);
        lab.after(RETURNS);
        let sends = lab.command_of(&who, 7, &["list"]);
        let [(HERE, Reply::Browser { words, .. })] = sends.as_slice() else { panic!("{sends:?}") };
        let call = words[1].clone();
        let listed = lab.answer(HERE, &call, "[]");
        assert!(!listed.contains("Balance") && !listed.contains("example.com"), "{listed}");
        assert!(listed.starts_with(r#"[{"page":1,"profile":"Work","allowed":false,"window":"MacBook","away":true},{"page":2,"terminal":7,"title":"App","#), "{listed}");
        // Default is not open to it either: the window here is of before that.
        profiles.set_agents(DEFAULT, crate::app::browser_profiles::Agents::Only(Vec::new()));
        let who = Asker::of(&profiles, Some("codex"), "Codex", "").told().into_bytes();
        assert_eq!(read(&lab.command_of(&who, 7, &["open", "http://localhost:3000/"])), format!("failed: {BEFORE}"));
        let listed = read(&lab.command_of(&who, 7, &["list"]));
        assert!(listed.contains(r#"{"page":2,"profile":"Default","allowed":false"#), "{listed}");
        lab.told(HERE, &["knows", "profiles"], "");
        assert_eq!(lab.command_of(&who, 7, &["open", "http://localhost:3000/"]).len(), 1);
    }

    /// An agent reads the list and goes on at once with a page that a person
    /// opened a moment ago.
    #[test]
    fn a_page_of_a_list_answers_by_its_number_before_its_window_told_of_it() {
        let mut lab = Lab::both();
        lab.told(HERE, &["page", "3", "0"], r#"{"title":"Docs","url":"https://example.com/","terminal":0}"#);
        let calls: Vec<String> = lab.command(7, &["list"]).iter().map(|(_, reply)| match reply {
            Reply::Browser { words, .. } => words[1].clone(),
            other => panic!("{other:?}"),
        }).collect();
        lab.answer(HERE, &calls[0], r#"[{"page":3,"title":"Docs"}]"#);
        let listed = lab.answer(MACBOOK, &calls[1], r#"[{"page":3,"title":"New"}]"#);
        assert_eq!(listed, r#"[{"page":3,"title":"Docs"},{"page":4,"title":"New","window":"MacBook"}]|"#);
        let (client, call, words) = lab.asked(7, &["feedback", "4"]);
        assert_eq!((client, words.as_str()), (MACBOOK, "feedback 3"));
        assert_eq!(lab.answer(MACBOOK, &call, r#"{"page":3,"note":"here"}"#), r#"{"page":4,"note":"here"}|"#);
        // That is its number for its window as well. Closed, it is no page.
        let numbered = lab.told(MACBOOK, &["page", "3", "0"], r#"{"title":"New","url":"http://localhost:3000/","terminal":0}"#);
        assert_eq!(numbered, [(MACBOOK, asks(vec!["number".into(), "3".into(), "4".into()], Vec::new()))]);
        assert_eq!(lab.asked(7, &["text", "4"]).2, "text 3");
        lab.told(MACBOOK, &["gone", "3"], "");
        assert_eq!(read(&lab.command(7, &["text", "4"])), "failed: No such page. Use browser list for open pages.");
    }

    #[test]
    fn a_page_whose_window_is_away_answers_again_by_the_same_number() {
        let mut lab = Lab::both();
        lab.told(HERE, &["page", "1", "0"], r#"{"title":"","url":"https://example.com/","terminal":0}"#);
        lab.told(MACBOOK, &["page", "1", "0"], r#"{"title":"App","url":"http://localhost:3000/","terminal":7}"#);
        let (_, call, _) = lab.asked(7, &["wait", "2"]);
        lab.told(MACBOOK, &["took", &call], "");
        // Who waited for it hears so as soon as it is not back by itself, and
        // whoever asks from then on hears it at once.
        assert_eq!(lab.pages.left(MACBOOK, lab.now), []);
        assert_eq!(lab.after(RETURNS - Duration::from_millis(1)), []);
        assert_eq!(read(&lab.after(Duration::from_millis(1))), AWAY);
        assert_eq!(read(&lab.command(7, &["text", "2"])), AWAY);
        // It is back on another connection, and tells what it has: one page
        // was closed meanwhile.
        lab.now += Duration::from_secs(3600);
        assert_eq!(lab.macbook(12), [(12, Reply::Done)]);
        lab.told(12, &["page", "1", "2"], r#"{"title":"App","url":"http://localhost:3000/","terminal":7}"#);
        lab.told(12, &["all", "1"], "");
        let (client, _, words) = lab.asked(7, &["text", "2"]);
        assert_eq!((client, words.as_str()), (12, "text 1"));
        lab.told(12, &["all"], "");
        assert_eq!(read(&lab.command(7, &["text", "2"])), "failed: No such page. Use browser list for open pages.");
    }

    /// A link gives way to the next while a window is asked: it goes on with
    /// what it heard, and hears the rest again.
    #[test]
    fn what_a_window_was_asked_goes_on_over_its_next_connection() {
        let mut lab = Lab::both();
        lab.told(MACBOOK, &["page", "1", "0"], r#"{"title":"","url":"http://localhost:3000/","terminal":7}"#);
        let (_, heard, _) = lab.asked(7, &["wait", "1"]);
        lab.told(MACBOOK, &["took", &heard], "");
        let (_, unheard, _) = lab.asked(7, &["click", "1", "#save"]);
        assert_eq!(lab.pages.left(MACBOOK, lab.now), []);
        lab.now += Duration::from_millis(200);
        let again = || asks(["asks", &unheard, "7", "click", "1", "#save"].map(String::from).to_vec(), Vec::new());
        assert_eq!(lab.macbook(12), [(12, Reply::Done), (12, again())]);
        assert_eq!(lab.after(RETURNS), []);
        assert_eq!(lab.answer(12, &heard, "ready\n"), "ready\n|");
        // The next one may begin before the last is seen to end.
        assert_eq!(lab.macbook(13), [(13, Reply::Done), (13, again())]);
        assert_eq!(lab.pages.left(12, lab.now), []);
        assert_eq!(lab.answer(13, &unheard, "clicked\n"), "clicked\n|");
    }

    /// It is asked in the moment in which one link gives way to the next.
    #[test]
    fn what_a_window_is_asked_between_two_connections_waits_for_the_next() {
        let mut lab = Lab::both();
        lab.told(MACBOOK, &["page", "1", "0"], r#"{"title":"","url":"http://localhost:3000/","terminal":7}"#);
        assert_eq!(lab.pages.left(MACBOOK, lab.now), []);
        lab.now += Duration::from_millis(200);
        assert_eq!(lab.command(7, &["text", "1"]), []);
        assert_eq!(lab.command(7, &["text", "current"]), []);
        assert_eq!(lab.pages.due(), Some(lab.now - Duration::from_millis(200) + RETURNS));
        let sends = lab.macbook(12);
        let [(12, Reply::Done), (12, Reply::Browser { words, .. }), (12, Reply::Browser { words: current, .. })] = sends.as_slice() else { panic!("{sends:?}") };
        assert_eq!((&words[2..], &current[2..]), (&["7", "text", "1"].map(String::from)[..], &["7", "text", "current"].map(String::from)[..]));
        assert_eq!(lab.answer(12, &words[1], "all of it\n"), "all of it\n|");
        // One that does not come back is away for both that asked meanwhile.
        assert_eq!(lab.pages.left(12, lab.now), []);
        assert_eq!(lab.command(7, &["text", "1"]), []);
        assert_eq!(read(&lab.after(RETURNS)), format!("{AWAY}{AWAY}"));
    }

    #[test]
    fn a_window_that_does_not_say_that_it_was_asked_is_away_too() {
        let mut lab = Lab::both();
        lab.told(MACBOOK, &["page", "1", "0"], r#"{"title":"","url":"http://localhost:3000/","terminal":7}"#);
        lab.asked(7, &["text", "1"]);
        assert_eq!(lab.pages.due(), Some(lab.now + TAKES));
        assert_eq!(lab.after(TAKES - Duration::from_millis(1)), []);
        assert_eq!(read(&lab.after(Duration::from_millis(1))), AWAY);
        // One that said it may take as long as the page does.
        let (_, call, _) = lab.asked(7, &["wait", "1"]);
        lab.told(MACBOOK, &["took", &call], "");
        assert_eq!(lab.pages.due(), None);
        assert_eq!(lab.after(TAKES * 3), []);
        assert_eq!(lab.answer(MACBOOK, &call, "ready\n"), "ready\n|");
    }

    #[test]
    fn a_window_that_was_closed_leaves_no_page() {
        let mut lab = Lab::both();
        for client in [HERE, MACBOOK] {
            lab.told(client, &["page", "1", "0"], r#"{"title":"","url":"https://example.com/","terminal":7}"#);
        }
        // The one on this computer ends with its connection, the other one
        // says so; and so does the next App on that computer.
        lab.pages.left(HERE, lab.now);
        assert_eq!(read(&lab.command(7, &["text", "1"])), "else: No such page. Use browser list for open pages.");
        lab.told(MACBOOK, &["leaves"], "");
        assert_eq!(read(&lab.command(7, &["text", "2"])), "else: No window of Moonship is open.");
        lab.macbook(MACBOOK);
        lab.told(MACBOOK, &["page", "1", "0"], r#"{"title":"","url":"https://example.com/","terminal":7}"#);
        lab.pages.left(MACBOOK, lab.now);
        lab.pages.begins(13, &["run-n", "dev-m", "MacBook", "over"], lab.now).unwrap();
        assert_eq!(read(&lab.command(7, &["text", "1"])), "else: No such page. Use browser list for open pages.");
        // One that never comes back is forgotten in the end.
        lab.pages.left(13, lab.now);
        lab.after(KEPT);
        assert!(lab.pages.windows.is_empty());
    }

    #[test]
    fn where_no_window_is_the_agent_has_the_address_to_tell() {
        let mut lab = Lab::new();
        assert_eq!(read(&lab.command(7, &["open", "--background", "http://localhost:3000/"])), "else: No window of Moonship is open that could show it. Tell the person the address: http://localhost:3000/");
        assert_eq!(read(&[(AGENT, lab.pages.status(Some(7)))]), "else: No window of Moonship is open.");
        lab.macbook(MACBOOK);
        assert_eq!(read(&[(AGENT, lab.pages.status(Some(7)))]), "(available\nA page opens in the window on MacBook.\n)");
        lab.here();
        lab.told(HERE, &["claim", "7", "0"], "");
        assert_eq!(read(&[(AGENT, lab.pages.status(Some(7)))]), "(available\n)");
    }

    #[test]
    fn a_page_comes_to_the_window_that_takes_it_with_its_number() {
        let mut lab = Lab::both();
        lab.told(HERE, &["page", "1", "0"], r#"{"title":"App","url":"http://localhost:3000/","terminal":7,"workspace":"w1"}"#);
        lab.told(HERE, &["page", "2", "0"], r#"{"title":"Bank","url":"https://example.com/","terminal":0,"private":true}"#);
        // The other window hears of it, but of no private one; the one that
        // has them hears nothing.
        let told = lab.pages.elsewhere(|_| false);
        let [(MACBOOK, Reply::Browser { words, payload })] = told.as_slice() else { panic!("{told:?}") };
        assert_eq!(words[..], ["pages"]);
        assert_eq!(String::from_utf8_lossy(payload), r#"[{"page":1,"terminal":7,"title":"App","url":"http://localhost:3000/","workspace":"w1","profile":"","typed":false,"window":"studio","here":true,"away":false}]"#);
        let [(MACBOOK, Reply::Browser { words, payload })] = &lab.told(MACBOOK, &["take", "1"], "")[..] else { panic!() };
        assert_eq!(words[..], ["open", "1"]);
        assert!(String::from_utf8_lossy(payload).contains(r#""url":"http://localhost:3000/""#));
        // Until it is there, the one that had it answers for it.
        assert_eq!(lab.asked(7, &["text", "1"]).0, HERE);
        assert_eq!(lab.told(MACBOOK, &["page", "31", "1"], r#"{"title":"","url":"http://localhost:3000/","terminal":7,"workspace":"w1"}"#), [(HERE, asks(vec!["taken".into(), "1".into()], Vec::new()))]);
        let (client, call, words) = lab.asked(7, &["text", "1"]);
        assert_eq!((client, words.as_str()), (MACBOOK, "text 31"));
        assert_eq!(lab.answer(MACBOOK, &call, "App\n"), "App\n|");
        // What the other one still tells of it is of before.
        lab.told(HERE, &["page", "1", "0"], r#"{"title":"late","url":"http://localhost:3000/","terminal":7}"#);
        lab.told(HERE, &["gone", "1"], "");
        let (client, call, _) = lab.asked(7, &["text", "1"]);
        assert_eq!(client, MACBOOK);
        assert_eq!(lab.answer(MACBOOK, &call, "App\n"), "App\n|");
        // One whose window is away can be taken as well: it lets go of it
        // once it is back.
        lab.pages.left(MACBOOK, lab.now);
        lab.told(HERE, &["take", "1"], "");
        assert_eq!(lab.told(HERE, &["page", "3", "1"], r#"{"title":"","url":"http://localhost:3000/","terminal":7}"#), []);
        assert_eq!(lab.asked(7, &["text", "1"]).0, HERE);
        assert_eq!(lab.macbook(14), [(14, Reply::Done), (14, asks(vec!["taken".into(), "31".into()], Vec::new()))]);
        lab.told(14, &["page", "31", "1"], r#"{"title":"","url":"http://localhost:3000/","terminal":7}"#);
        assert_eq!(lab.asked(7, &["text", "1"]).0, HERE);
    }

    #[test]
    fn after_an_update_an_agent_waits_until_the_windows_are_back() {
        let mut lab = Lab::both();
        lab.told(MACBOOK, &["claim", "7", "0"], "");
        let (_, call, _) = lab.asked(7, &["open", "http://localhost:3000/"]);
        lab.told(MACBOOK, &["took", &call], "");
        // Who waits as this Core ends hears why, and its windows begin anew.
        let (sends, windows) = lab.pages.ends();
        assert_eq!(read(&sends), "failed: Moonship was updated on this computer meanwhile. Try again.");
        assert_eq!(windows, [HERE, MACBOOK]);
        lab.pages.begun_anew(lab.now);
        assert_eq!(lab.command(7, &["open", "http://localhost:3000/"]), []);
        // The nearer one is back first: it is not the one.
        lab.here();
        assert_eq!(lab.after(Duration::from_secs(1)), []);
        lab.macbook(MACBOOK);
        lab.told(MACBOOK, &["claim", "7", "5000"], "");
        assert_eq!(lab.pages.due(), Some(lab.now - Duration::from_secs(1) + RETURNS));
        let sends = lab.after(RETURNS - Duration::from_secs(1));
        let [(MACBOOK, Reply::Browser { words, .. })] = sends.as_slice() else { panic!("{sends:?}") };
        assert_eq!(words[2..], ["7", "open", "http://localhost:3000/"]);
    }

    /// A large answer is passed on as it comes, and one that broke off is
    /// never taken for a whole one.
    #[test]
    fn a_large_answer_is_passed_on_with_its_end() {
        let said = |words: &str, payload: &[u8]| Request::Browser { words: vec![words.into()], payload: payload.to_vec() }.encode();
        let whole = [said("part", b"\x89PNG"), said("part", b"rest"), said("end", b"")].concat();
        let mut out = Vec::new();
        carry(&mut whole.as_slice(), &mut out).unwrap();
        assert_eq!(out, [Reply::Output { bytes: b"\x89PNG".to_vec() }.encode(), Reply::Output { bytes: b"rest".to_vec() }.encode(), Reply::Exited { status: 0 }.encode()].concat());
        let mut out = Vec::new();
        assert!(carry(&mut &whole[..whole.len() - 3], &mut out).is_err());
        assert!(!out.ends_with(&Reply::Exited { status: 0 }.encode()));
    }
}

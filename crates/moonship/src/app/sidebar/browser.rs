//! The browser of a project: one tab at the end of its strip, whatever number
//! of pages is open in it, and over the page in front a head of its own with
//! the tabs of its pages and all that is done with it, in one place and always
//! in one order: its profile, its tools, beside the session or not, the whole
//! window, and its end. It stands in the place of the sessions or, where the
//! person asked for that, beside them; and it fills the window alone, its head
//! at the window's top.
use super::*;
use crate::app::browser_pane::{Place, Slot, Stand, fits};
use crate::app::{look, menus::Command, shortcuts};
use std::fmt::Write as _;

/// What its tab says.
const BROWSER: &str = "Browser";
/// How wide its tab is with its globe alone, where the sessions need the room.
pub(super) const GLOBE: f64 = 34.;
/// And beside its name, as a session's: the globe before it, the cross after.
const AROUND: f64 = 62.;

/// The least and the most the tab of a page is made, what it has beside its
/// title, and the room between two.
const LEAST: f64 = 80.;
const MOST: f64 = 200.;
const PAGE: f64 = 56.;
const GAP: f64 = 2.;
/// How far a page's tab begins under the top of the head, and how round it is
/// there: at its foot it goes over into the browser's toolbar.
const TOP: f64 = 5.;
const ROUND: f64 = 8.;
/// A button of the head, and the head's own margin.
const SIDE: f64 = 26.;
const EDGE: f64 = 6.;
/// From where on the profile says its name in the head.
const NAMED: f64 = 640.;
pub(super) const TITLE: Style = Style::Pill;
/// How the tabs there is no room for are counted: "+3".
const MORE: Style = Style::Pill;
/// The way back from the whole window, in words.
const EXIT: &str = "Exit Full Window";
const EXIT_STYLE: Style = Style::Message;

/// The browser's head as it is laid out: its pages' tabs, those that have no
/// room, and its buttons.
#[derive(Default)]
pub(super) struct Head {
    pub rect: Rect,
    pages: Vec<(u32, Rect)>,
    more: Vec<u32>,
    pub buttons: Vec<(Button, Rect)>,
    /// What is left between the tabs and the buttons at its end.
    pub free: Rect,
}

/// How a tab of the strip stands to what the card shows: it has the keys, it
/// is in sight beside what has them, or neither.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Seen {
    Front,
    Shown,
    Back,
}

impl Seen {
    pub fn word(self) -> &'static str {
        match self {
            Seen::Front => "front",
            Seen::Shown => "shown",
            Seen::Back => "back",
        }
    }
}

impl Bar {
    /// The session the window is at: the one keys go to, also while they go to
    /// the browser, which is its project's and stands before it or beside it.
    /// Where the browser is of a project without one, its page.
    pub fn session_in_front(&self) -> Option<u32> {
        let front = self.selection()?;
        if self.browsers.page(front).is_none() {
            return Some(front);
        }
        self.focus().filter(|&id| self.in_one_strip(id, front)).or(Some(front))
    }

    /// Whether two Terminals, Helpers or pages stand in one strip. Until a
    /// listing names its workspace, a new Terminal stands alone with the pages
    /// that were opened from it.
    pub fn in_one_strip(&self, a: u32, b: u32) -> bool {
        match (self.workspace_id(a), self.workspace_id(b)) {
            (Some(a), Some(b)) => a == b || self.strip_of(a).contains(&b),
            (None, None) => {
                let root = |id: u32| self.sidebar.helpers.root(self.browsers.opener(id).unwrap_or(id));
                root(a) == root(b)
            }
            _ => false,
        }
    }

    /// The pages of the browser in the strip in front, in the order of their
    /// tabs. Beside the page new work is written on that is its project's.
    pub fn browser_pages(&self) -> Vec<u32> {
        let Some(page) = &self.new_work else { return self.pages_in_front() };
        let there = page.of.as_deref().filter(|of| self.here(of)).map(|of| self.strip_of(of)).unwrap_or_default();
        self.browsers.keys().filter(|&key| self.workspace_id(key).is_some_and(|ws| there.contains(&ws))).collect()
    }

    /// Those of what the card shows, whatever stands over that.
    pub(super) fn pages_in_front(&self) -> Vec<u32> {
        let Some(front) = self.session_in_front() else { return Vec::new() };
        self.browsers.keys().filter(|&key| self.in_one_strip(front, key)).collect()
    }

    /// The page the browser shows of these: the one keys go to, else the one
    /// used last, else one that another window shows.
    fn shown_of(&self, pages: &[u32]) -> Option<u32> {
        let front = self.browsers.selection().filter(|key| pages.contains(key));
        front.or_else(|| self.browsers.last_used(|key| pages.contains(&key))).or_else(|| pages.last().copied())
    }

    /// The page that comes in front with the browser's tab.
    pub fn page_of_tab(&self) -> Option<u32> {
        self.shown_of(&self.browser_pages())
    }

    /// The key the browser of the strip in front is kept by: its project's
    /// folder, or the work itself where it is in no project.
    pub(super) fn strip_key(&self) -> String {
        let of = self.session_in_front().and_then(|id| self.workspace_id(id));
        of.map_or_else(String::new, |id| self.strip_key_of(id))
    }

    pub(super) fn strip_key_of(&self, workspace: &str) -> String {
        match self.projects.find(workspace) {
            Some(ws) if !ws.temp => ws.root.clone(),
            _ => workspace.to_owned(),
        }
    }

    /// Whether the browser of the strip in front stands beside its sessions:
    /// as the person wants it, whether there is room now or not.
    pub fn browser_beside(&self) -> bool {
        self.browsers.stand(&self.strip_key()).beside
    }

    /// Whether there is a session it can stand beside, and room for both.
    pub fn can_stand_beside(&self) -> bool {
        let page = self.shown_of(&self.pages_in_front());
        let session = page.is_some_and(|key| !self.is_elsewhere(key) && self.focus().is_some_and(|id| self.in_one_strip(id, key)));
        let room = || fits(self.panes_area(), self.scale, self.px(1.).max(1));
        session && self.new_work.is_none() && matches!(room(), (true, _) | (_, true))
    }

    /// Puts the browser beside the sessions of its project, on `side` or where
    /// there is most room, or back in its own tab: whether that is another
    /// stand than it had.
    pub fn stand_browser(&mut self, beside: bool, side: Option<Side>) -> bool {
        let strip = self.strip_key();
        let before = self.browsers.stand(&strip);
        let stand = Stand { beside, side: side.or(before.side.filter(|_| beside)), share: if side.is_some() && side != before.side { 0.5 } else { before.share } };
        if stand == before {
            return false;
        }
        self.browsers.set_stand(&strip, stand);
        self.lay_out(self.size, self.scale);
        true
    }

    /// The divider between the browser and the sessions goes to where the
    /// pointer has it, or back to the middle for none.
    pub fn resize_browser(&mut self, slot: Slot, point: Option<(f64, f64)>) {
        let strip = self.strip_key();
        self.browsers.resize(&strip, slot, point);
    }

    /// Moves that divider a step toward `side`: whether it went anywhere.
    pub fn nudge_browser(&mut self, side: Side) -> bool {
        let strip = self.strip_key();
        self.browser_is_beside() && self.browsers.nudge(&strip, side)
    }

    /// The page that takes the place of `key` as `leaving` close: the next one
    /// after it, else the one before it. One that another window shows would
    /// come over with that.
    pub fn page_after(&self, key: u32, leaving: &[u32]) -> Option<u32> {
        let pages: Vec<u32> = self.browsers.keys().filter(|&page| self.in_one_strip(key, page)).collect();
        let at = pages.iter().position(|&page| page == key)?;
        pages[at + 1..].iter().chain(pages[..at].iter().rev()).copied().find(|page| !leaving.contains(page) && !self.is_elsewhere(*page))
    }

    /// The browser beside the session shows this page from now on, and the keys
    /// stay where they are.
    pub fn show_beside(&mut self, key: u32) {
        let active = self.browsers.active;
        if let Some(page) = self.browsers.page(key) {
            self.browsers.show(page);
            self.browsers.active = active;
            self.lay_out(self.size, self.scale);
        }
    }

    /// Gives the browser its part of `area`, and leaves the sessions the rest:
    /// beside them where it stands there and both have room, all of it where
    /// its page has the keys, or nothing.
    pub(super) fn place_browser(&mut self, area: &mut Rect) {
        let page = self.shown_of(&self.pages_in_front());
        let front = self.browsers.selection();
        (self.browsers.slot, self.browser_by) = (None, None);
        let Some(key) = page else { return };
        if self.filled.is_some() {
            return self.browsers.alone(key, self.card(), self.px(size::STRIP));
        }
        let (head, line) = (self.px(size::HEAD), self.px(1.).max(1));
        let session = self.focus().is_some_and(|id| self.in_one_strip(id, key));
        let stand = self.browsers.stand(&self.strip_key());
        if stand.beside && session && !self.is_elsewhere(key) && self.browsers.beside(key, stand, area, self.scale, line, head) {
            self.browser_by = self.browsers.slot.and_then(|slot| Some((key, slot.side?)));
        } else if front == Some(key) {
            self.browsers.alone(key, *area, head);
        }
    }

    /// Where the browser stands beside the sessions once a zoom over it ends,
    /// by the page it shows; `area` is cut to what they have there.
    pub(super) fn browser_there(&self, area: &mut Rect) -> Option<(u32, Rect)> {
        let (key, _) = self.browser_by?;
        let stand = self.browsers.stand(&self.strip_key());
        self.browsers.cut_for(key, stand, area, self.scale, self.px(1.).max(1), self.px(size::HEAD)).map(|slot| (key, slot.frame))
    }

    /// The browser is all the card shows.
    pub(super) fn browser_alone(&self) -> bool {
        self.browsers.slot.is_some_and(|slot| slot.side.is_none())
    }

    /// The browser is in sight beside the sessions.
    pub fn browser_is_beside(&self) -> bool {
        self.browsers.slot.is_some_and(|slot| slot.side.is_some())
    }

    /// Its page has the keys, and nothing stands over it.
    pub fn browser_in_front(&self) -> bool {
        self.browsers.active.is_some() && self.new_work.is_none() && !self.file_replaces_terminal()
    }

    /// How its tab stands to what the card shows.
    fn browser_seen(&self) -> Seen {
        if self.browser_in_front() {
            Seen::Front
        } else if self.browser_is_beside() && self.new_work.is_none() && !self.file_replaces_terminal() {
            Seen::Shown
        } else {
            Seen::Back
        }
    }

    /// How a session's tab, `front` where it has the keys, stands to that: it
    /// is in sight, too, beside the browser that has them.
    pub(super) fn session_seen(&self, front: bool, ids: &[u32]) -> Seen {
        let beside = || self.browser_in_front() && self.browser_is_beside() && self.focus().is_some_and(|id| ids.contains(&id));
        if front {
            Seen::Front
        } else if beside() {
            Seen::Shown
        } else {
            Seen::Back
        }
    }

    /// How wide its tab is, with its name.
    pub(super) fn browser_tab_wide(&self) -> i32 {
        self.wide(Style::Tab, BROWSER) + self.px(AROUND)
    }

    /// Its tab in the strip.
    pub(super) fn browser_tab(&self) -> Option<Rect> {
        self.tabs.browser
    }

    /// The cross of its tab: none where that is its globe alone.
    pub(super) fn browser_cross(&self) -> Option<Rect> {
        self.tabs.browser.filter(|r| r.width > self.px(GLOBE)).map(|r| self.cross(r))
    }

    pub(super) fn browser_texts(&self) -> impl Iterator<Item = (Style, String)> + '_ {
        let titles = self.browsers.keys().flat_map(|key| [self.name(key).into_owned(), self.page_tab_title(key).into_owned()]).map(|title| (TITLE, title));
        let counts = (1..=self.browsers.keys().count()).map(|count| (MORE, format!("+{count}")));
        titles.chain(counts).chain([(Style::Tab, BROWSER.to_owned()), (EXIT_STYLE, EXIT.to_owned())])
    }

    /// Lays out the browser's head over its page.
    pub(super) fn arrange_head(&mut self) {
        self.head = self.browsers.slot.map(|slot| self.arranged_head(slot.key, slot.head_rect())).unwrap_or_default();
    }

    fn arranged_head(&self, front: u32, rect: Rect) -> Head {
        let px = |n: f64| self.px(n);
        let filled = self.filled.is_some();
        let (side, gap) = (px(SIDE), px(GAP));
        // At the window's top its buttons are on the line of the window's own.
        let middle = if filled { px(size::LINE) } else { rect.y + rect.height / 2 };
        let square = |x: i32| Rect { x, y: middle - side / 2, width: side, height: side };
        let start = if filled { px(self.lights()).max(rect.x + px(EDGE)) } else { rect.x + px(EDGE) };
        let mut end = rect.x + rect.width - px(EDGE) - if filled { self.frame_end_room() } else { 0 };
        let mut head = Head { rect, ..Head::default() };
        let pages = self.pages_in_front();
        let more = self.more_pages_wide(pages.len());
        // One page's tab, the button with the others and "+" keep their room;
        // of the buttons at the end those stay longest that lead out of here.
        let least = px(LEAST) + gap + if pages.len() > 1 { more + gap } else { 0 } + side + gap;
        let mut put = |button: Button, width: i32| {
            let fits = end - width - start >= least;
            if fits {
                end -= width;
                head.buttons.push((button, Rect { width, ..square(end) }));
                end -= gap;
            }
            fits
        };
        if filled {
            // The way back alone: the cross of the window itself is near.
            let words = self.wide(EXIT_STYLE, EXIT) + px(34.);
            let _ = put(Button::BrowserBack, words) || put(Button::BrowserBack, side);
        } else {
            put(Button::BrowserClose, side);
            put(Button::BrowserFill, side);
            if self.can_stand_beside() {
                put(Button::BrowserBeside, side);
            }
        }
        put(Button::PageMenu(front), side);
        if let Some(named) = self.profile_wide(front) {
            let _ = rect.width >= px(NAMED) && put(Button::PageProfile(front), named) || put(Button::PageProfile(front), side);
        }
        put(Button::PageLook(front), side);
        let room = end - start - side - gap;
        let ideal: Vec<i32> = pages.iter().map(|&key| crate::between(self.wide(TITLE, &self.page_tab_title(key)) + self.page_marks_wide(key) + px(PAGE), px(LEAST), px(MOST)) + gap).collect();
        let fits = |space: i32| (space / (px(LEAST) + gap)).max(1) as usize;
        let all = ideal.iter().sum::<i32>() <= room || pages.len() <= fits(room);
        let space = if all { room } else { room - more - gap };
        let count = if all { pages.len() } else { fits(space).min(pages.len()) };
        // The page in front is always among them.
        let at = pages.iter().position(|&key| key == front).unwrap_or(0);
        let skip = (at + 1).saturating_sub(count);
        let widths = tabs::fit(&ideal[skip..skip + count], space);
        let mut x = start;
        for (i, &key) in pages.iter().enumerate() {
            let Some(width) = i.checked_sub(skip).and_then(|i| widths.get(i)) else {
                head.more.push(key);
                continue;
            };
            let y = rect.y + px(TOP);
            head.pages.push((key, Rect { x, y, width: (width - gap).max(1), height: rect.y + rect.height - y }));
            x += width;
        }
        if !head.more.is_empty() {
            head.buttons.push((Button::BrowserMore, Rect { width: more, ..square(x) }));
            x += more + gap;
        }
        head.buttons.push((Button::BrowserNew, square(x)));
        x += side + gap;
        head.free = Rect { x, width: (end - x).max(0), ..square(x) };
        head
    }

    fn more_pages_wide(&self, count: usize) -> i32 {
        self.px(7.) + self.wide(MORE, &format!("+{count}")) + self.px(3. + 10. + 7.)
    }

    /// Whether the head is in sight.
    fn head_shows(&self) -> bool {
        self.browsers.slot.is_some() && self.new_work.is_none() && !self.file_replaces_terminal()
    }

    /// The pages' tabs in the head, where that is in sight.
    pub(super) fn page_tabs(&self) -> &[(u32, Rect)] {
        if self.head_shows() { &self.head.pages } else { &[] }
    }

    /// Its buttons, and the cross of each page.
    pub(super) fn head_buttons(&self) -> Vec<(Button, Rect)> {
        if !self.head_shows() {
            return Vec::new();
        }
        let crosses = self.head.pages.iter().filter_map(|&(key, r)| Some((Button::Close(key), self.page_cross(key, r)?)));
        self.head.buttons.iter().copied().chain(crosses).collect()
    }

    /// Where on its tab a page says what it is: what stands there is on the
    /// line of the head's buttons, though the tab reaches down to the toolbar.
    pub(super) fn page_words(&self, tab: Rect) -> Rect {
        Rect { height: tab.height - self.px(TOP), ..tab }
    }

    /// Where a page's tab is closed. A tab as narrow as they get shows it
    /// under the pointer and on the page in front.
    fn page_cross(&self, key: u32, tab: Rect) -> Option<Rect> {
        let side = self.px(18.);
        let front = self.browsers.slot.is_some_and(|slot| slot.key == key);
        let over = self.pointer.is_some_and(|(x, y)| tab.contains(x, y));
        let words = self.page_words(tab);
        (front || over || tab.width >= self.px(LEAST + 20.)).then(|| Rect { x: tab.x + tab.width - side - self.px(6.), y: words.y + (words.height - side) / 2, width: side, height: side })
    }

    /// What of the browser is at a pixel: the tab of one of its pages, or the
    /// browser itself, by its tab in the strip or by the free room of its head,
    /// with the page it shows. By it, that is pressed or dragged.
    pub fn browser_at(&self, x: f64, y: f64) -> Option<(u32, bool)> {
        if self.owns(x) || self.panel_covers(x) {
            return None;
        }
        if self.tabs.browser.is_some_and(|r| r.contains(x, y)) {
            return Some((self.page_of_tab()?, true));
        }
        if let Some(&(key, _)) = self.page_tabs().iter().find(|(_, r)| r.contains(x, y)) {
            return Some((key, false));
        }
        let slot = self.browsers.slot.filter(|_| self.head_shows())?;
        self.head.rect.contains(x, y).then_some((slot.key, true))
    }

    /// Whether that is the browser's tab in the strip.
    pub fn browser_tab_at(&self, x: f64, y: f64) -> bool {
        !self.owns(x) && !self.panel_covers(x) && self.tabs.browser.is_some_and(|r| r.contains(x, y))
    }

    /// The pages a menu offers, those whose tabs there is no room for, with
    /// their names.
    pub fn more_pages(&self) -> Vec<(u32, String)> {
        self.head.more.iter().map(|&key| (key, self.page_tab_title(key).into_owned())).collect()
    }

    /// How many pages the browser in front has.
    fn pages_word(count: usize) -> String {
        if count == 1 { "1 page".into() } else { format!("{count} pages") }
    }

    /// Who works in the browser now, each once.
    fn works_in_browser(&self, pages: &[u32]) -> String {
        let mut names: Vec<String> = Vec::new();
        for &key in pages.iter().filter(|&&key| !self.is_elsewhere(key)) {
            for name in self.page_agents(key).split(", ").filter(|name| !name.is_empty()) {
                if !names.iter().any(|known| known == name) {
                    names.push(name.to_owned());
                }
            }
        }
        names.join(", ")
    }

    /// What is told of the browser's tab, or of the tab of one of its pages.
    pub(super) fn browser_tip(&self, x: f64, y: f64) -> Option<String> {
        if self.browser_tab_at(x, y) {
            let pages = self.browser_pages();
            // Other windows have all of them: a press has this one here.
            if let Some((key, there)) = self.page_of_tab().and_then(|key| Some((key, self.page_there_tip(key)?))) {
                return Some(format!("{} · {there}", self.name(key)));
            }
            let who = self.works_in_browser(&pages);
            let works = if who.is_empty() { String::new() } else { format!(" · {who} works in it") };
            let recorded = if pages.iter().any(|&key| self.browsers.recording(key)) { " · A page is recorded" } else { "" };
            return Some(format!("{} · {}{works}{recorded}", shortcuts::hint("The browser of this project", Command::Browser), Self::pages_word(pages.len())));
        }
        let (key, _) = *self.page_tabs().iter().find(|(_, r)| r.contains(x, y))?;
        let who = if self.is_elsewhere(key) { String::new() } else { self.page_agents(key) };
        let works = if who.is_empty() { String::new() } else { format!("{who} works in it") };
        let recorded = if self.browsers.recording(key) { "Recorded now" } else { "" };
        let there = self.page_there_tip(key).unwrap_or_default();
        let branch = self.branch_of(key).filter(|branch| !branch.is_empty()).map(|branch| format!("On {branch}")).unwrap_or_default();
        let says = [self.name(key).as_ref(), self.page_profile_name(key).unwrap_or_default(), &works, recorded, &branch, &there].into_iter().filter(|said| !said.is_empty()).collect::<Vec<_>>().join(" · ");
        Some(says)
    }

    /// What its buttons say of themselves, where that goes by how it stands.
    pub(super) fn browser_button_tip(&self, button: Button) -> Option<String> {
        let count = self.pages_in_front().len();
        Some(match button {
            Button::BrowserBeside if self.browser_is_beside() => "Show the browser in its own tab again".into(),
            Button::BrowserBeside => "Show the browser beside the session".into(),
            Button::BrowserClose if count > 1 => format!("Close the browser with its {}", Self::pages_word(count)),
            Button::PageLook(key) if let Some(look) = self.page_look(key) => shortcuts::hint(&format!("This page stays in {look} mode: press to switch"), Command::SwitchPageLook),
            _ => return None,
        })
    }

    /// What the site of a page is told of the system, where somebody chose it.
    fn page_look(&self, key: u32) -> Option<&'static str> {
        self.browsers.state(key)?.dark.map(|dark| if dark { "dark" } else { "light" })
    }

    /// Whether a button stays pressed in: the browser stands beside the
    /// session, or its page is in the look somebody chose for it.
    fn stays_in(&self, button: Button) -> bool {
        match button {
            Button::BrowserBeside => self.browser_is_beside(),
            Button::PageLook(key) => self.page_look(key).is_some(),
            _ => false,
        }
    }

    /// What a page has before its title: a red dot while it is recorded, else
    /// its profile's mark or the globe, with a dot of the accent while an agent
    /// works in it. `behind` is what it lies on.
    pub(super) fn page_icon(&self, key: u32, r: Rect, points: f64, behind: Rgb, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        if self.browsers.recording(key) {
            return self.dot(r, 8., theme.chrome.status[4], marks);
        }
        if self.is_elsewhere(key) {
            return Paint { marks, scale: self.scale }.sized(r, Icon::Browser, points, theme.chrome.tertiary);
        }
        if !self.page_profile_mark(key, r, points, behind, theme, marks) {
            self.page_globe(key, r, points, theme, marks);
        }
        if !self.browsers.agents(key).is_empty() {
            self.works_dot(r, points, behind, theme, marks);
        }
    }

    /// The picture that the page's site has for its tabs, or a globe.
    pub(super) fn page_globe(&self, key: u32, r: Rect, points: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let Some(picture) = self.browsers.icon(key) else {
            return Paint { marks, scale: self.scale }.sized(r, Icon::Browser, points, theme.chrome.secondary);
        };
        let side = self.px(points + 1.);
        marks.push(Mark::Picture { key: picture, x: r.x + (r.width - side) / 2, y: r.y + (r.height - side) / 2, width: side as u16, height: side as u16 });
    }

    /// Whether the mark of a page's tab has a picture in it, which is drawn over
    /// the Terminals alone.
    fn pictured(&self, key: u32) -> bool {
        self.browsers.icon(key).is_some() && !self.browsers.recording(key) && !self.is_elsewhere(key)
    }

    /// Those marks, each where its page's tab leaves the room for it.
    pub fn page_pictures(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        for &(key, r) in self.page_tabs().iter().filter(|(key, _)| self.pictured(*key)) {
            self.page_icon(key, self.icon_on(r), 13., self.page_behind(key, r, theme), theme, marks);
        }
    }

    /// Where a page's tab has its mark.
    fn icon_on(&self, tab: Rect) -> Rect {
        Rect { x: tab.x + self.px(10.), width: self.px(13.), ..self.page_words(tab) }
    }

    /// What the tab of a page lies on: the toolbar's ground in front, else the
    /// head's, or that lit under the pointer.
    fn page_behind(&self, key: u32, tab: Rect, theme: &Theme) -> Rgb {
        let c = &theme.chrome;
        if self.browsers.slot.is_some_and(|slot| slot.key == key) {
            Self::toolbar(theme)
        } else if self.pointer.is_some_and(|(x, y)| tab.contains(x, y)) {
            over_it(c.window, c.hover)
        } else {
            c.window
        }
    }

    fn dot(&self, r: Rect, points: f64, ink: Rgb, marks: &mut Vec<Mark<'_>>) {
        let side = self.px(points);
        marks.push(filled(Rect { x: r.x + (r.width - side) / 2, y: r.y + (r.height - side) / 2, width: side, height: side }, points / 2., self.scale, tint(ink, 255)));
    }

    /// The dot at the upper right of an icon that says that an agent works
    /// there.
    fn works_dot(&self, r: Rect, points: f64, behind: Rgb, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let (side, edge) = (self.px(6.), self.px(1.5).max(1));
        let middle = (r.x + r.width / 2, r.y + r.height / 2);
        let dot = Rect { x: middle.0 + self.px(points / 2.) - side + self.px(1.5), y: middle.1 - self.px(points / 2.) - self.px(1.5), width: side, height: side };
        marks.push(filled(Rect { x: dot.x - edge, y: dot.y - edge, width: side + 2 * edge, height: side + 2 * edge }, 4.5, self.scale, tint(behind, 255)));
        marks.push(filled(dot, 3., self.scale, tint(theme.accent(), 255)));
    }

    /// The globe and the name of the browser's tab, in `r`.
    pub(super) fn browser_face(&self, r: Rect, ink: Rgb, behind: Rgb, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let pages = self.browser_pages();
        let named = r.width > self.px(GLOBE);
        let icon = if named { Rect { x: r.x + self.px(10.), width: self.px(14.), ..r } } else { r };
        if pages.iter().any(|&key| self.browsers.recording(key)) {
            self.dot(icon, 8., theme.chrome.status[4], marks);
        } else {
            Paint { marks, scale: self.scale }.sized(icon, Icon::Browser, 14., ink);
            if pages.iter().any(|&key| !self.browsers.agents(key).is_empty()) {
                self.works_dot(icon, 14., behind, theme, marks);
            }
        }
        if named {
            let x = r.x + self.px(32.);
            Paint { marks, scale: self.scale }.text(Rect { x, width: r.x + r.width - self.px(10.) - x, ..r }, BROWSER, Style::Tab, Align::Start, ink);
        }
    }

    /// Its tab in the strip.
    pub(super) fn browser_tab_marks(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let Some(r) = self.tabs.browser else { return };
        let c = &theme.chrome;
        let seen = self.browser_seen();
        let over = self.pointer.is_some_and(|(x, y)| self.browser_tab_at(x, y));
        let face = match seen {
            Seen::Front => Some(c.tab),
            Seen::Shown => Some(c.hover),
            Seen::Back => over.then_some(c.hover),
        };
        if let Some(face) = face {
            marks.push(filled(r, 8., self.scale, face));
        }
        let lit = over || seen != Seen::Back;
        self.browser_face(r, if lit { c.label } else { c.secondary }, face.map_or(theme.background, |face| over_it(theme.background, face)), theme, marks);
        if let Some(cross) = self.browser_cross().filter(|_| over || seen == Seen::Front) {
            self.cross_marks(cross, theme, marks);
        }
    }

    /// The browser's toolbar has this ground, and so the tab of the page that
    /// it shows: Chromium's own on a Mac, one of the window's colours on Linux,
    /// where the window draws it.
    pub fn toolbar(theme: &Theme) -> Rgb {
        match (cfg!(target_os = "linux"), theme.is_dark()) {
            (true, _) => theme.background,
            (false, true) => [0x1f, 0x1f, 0x1f],
            (false, false) => [0xff; 3],
        }
    }

    /// The head: its ground, its pages' tabs, that of the page in front grown
    /// into the toolbar under it, and its buttons.
    pub(super) fn head_marks(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let Some(slot) = self.browsers.slot.filter(|_| self.new_work.is_none()) else { return };
        let c = &theme.chrome;
        let (rect, toolbar) = (self.head.rect, Self::toolbar(theme));
        let filled_window = self.filled.is_some();
        let keys = self.browsers.active.is_some();
        marks.push(Mark::Clip(Some(rect)));
        // At the window's top it has the card's corners.
        let round = if filled_window { size::RADIUS } else { 0. };
        marks.push(filled(Rect { height: rect.height + self.px(round), ..rect }, round, self.scale, tint(c.window, 255)));
        let over = |r: Rect| self.pointer.is_some_and(|(x, y)| r.contains(x, y));
        let front = |key: u32| slot.key == key;
        for (i, &(key, r)) in self.head.pages.iter().enumerate() {
            let hot = over(r);
            if front(key) {
                marks.push(filled(Rect { height: r.height + self.px(ROUND), ..r }, ROUND, self.scale, tint(toolbar, 255)));
            } else if hot {
                let face = Rect { y: r.y + self.px(1.), height: r.height - self.px(6.), ..r };
                marks.push(filled(face, 7., self.scale, c.hover));
            } else {
                // A line parts two that are both in the back.
                let next = self.head.pages.get(i + 1);
                if next.is_none_or(|&(next, at)| !front(next) && !over(at)) {
                    let line = self.px(1.).max(1);
                    marks.push(filled(Rect { x: r.x + r.width + (self.px(GAP) - line) / 2, y: r.y + self.px(8.), width: line, height: r.height - self.px(18.) }, 0., self.scale, c.rule));
                }
            }
            let words = self.page_words(r);
            if !self.pictured(key) {
                self.page_icon(key, self.icon_on(r), 13., self.page_behind(key, r, theme), theme, marks);
            }
            let cross = self.page_cross(key, r);
            let end = self.draw_page_marks(key, words, self.page_marks_end(r), theme, marks);
            let end = end.min(cross.map_or(r.x + r.width - self.px(8.), |cross| cross.x - self.px(2.)));
            let ink = if front(key) && keys || hot { c.label } else { c.secondary };
            let x = r.x + self.px(29.);
            let place = self.page_place(key).unwrap_or_default();
            let title = self.wide(TITLE, &self.page_tab_title(key));
            self.draw_page_title(key, Rect { x, width: (end - x).max(0).min(title + 1), ..words }, TITLE, ink, marks);
            let at = x + title + self.px(5.);
            if !place.is_empty() && at < end {
                Paint { marks, scale: self.scale }.text(Rect { x: at, width: end - at, ..words }, &place, TITLE, Align::Start, c.tertiary);
            }
            if let Some(cross) = cross {
                self.cross_marks(cross, theme, marks);
            }
        }
        for &(button, r) in &self.head.buttons {
            match button {
                Button::PageProfile(key) => self.profile_marks(key, r, theme, marks),
                Button::BrowserMore => self.more_pages_marks(r, theme, marks),
                Button::BrowserBack if r.width > r.height => self.exit_marks(r, theme, marks),
                _ if self.stays_in(button) => {
                    marks.push(filled(r, 7., self.scale, c.tab));
                    Paint { marks, scale: self.scale }.sized(r, button.icon(), 15., c.label);
                }
                _ => self.button_mark(button, r, if button == Button::BrowserClose { 14. } else { 15. }, theme, marks),
            }
        }
        marks.push(Mark::Clip(None));
    }

    /// The way back from the whole window.
    fn exit_marks(&self, r: Rect, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let c = &theme.chrome;
        let over = look::lit(r, self.pointer.is_some_and(|(x, y)| r.contains(x, y)));
        let mut p = Paint { marks, scale: self.scale };
        p.fill(r, 7., if over { c.tab } else { c.tile });
        let ink = c.label;
        p.sized(Rect { x: r.x + p.px(8.), width: p.px(13.), ..r }, Icon::Smaller, 13., ink);
        let x = r.x + p.px(26.);
        p.text(Rect { x, width: r.x + r.width - p.px(6.) - x, ..r }, EXIT, EXIT_STYLE, Align::Start, ink);
    }

    fn more_pages_marks(&self, r: Rect, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let c = &theme.chrome;
        let over = look::lit(r, self.pointer.is_some_and(|(x, y)| r.contains(x, y))) || self.lit.get() == Some(Button::BrowserMore);
        let mut p = Paint { marks, scale: self.scale };
        if over {
            p.fill(r, 7., c.tab);
        }
        let ink = if over { c.label } else { c.secondary };
        let words = format!("+{}", self.head.more.len());
        let (x, wide) = (r.x + p.px(7.), self.wide(MORE, &words));
        p.text(Rect { x, width: wide + 1, ..r }, &words, MORE, Align::Start, ink);
        p.sized(Rect { x: x + wide + p.px(3.), width: p.px(10.), ..r }, Icon::Down, 10., ink);
    }

    /// Where the marks of a page stop on its tab: where its cross is.
    pub(super) fn page_marks_end(&self, tab: Rect) -> i32 {
        tab.x + tab.width - self.px(26.)
    }

    /// What a page's tab shows while it is dragged: its icon and its title.
    pub(super) fn page_face(&self, key: u32, r: Rect, behind: Rgb, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        self.page_icon(key, Rect { x: r.x + self.px(10.), width: self.px(13.), ..r }, 13., behind, theme, marks);
        let x = r.x + self.px(29.);
        self.draw_page_title(key, Rect { x, width: (r.x + r.width - self.px(10.) - x).max(0), ..r }, TITLE, theme.chrome.label, marks);
    }

    /// Where a page let go of over the head goes among the others, and the
    /// line that shows so: none where it stays.
    pub(super) fn page_drop(&self, id: u32, (x, y): (f64, f64)) -> Option<(Place, Rect)> {
        if !self.head_shows() || !self.head.rect.contains(x, y) {
            return None;
        }
        let tabs = &self.head.pages;
        let &(over, r) = tabs.iter().rfind(|(_, r)| x >= f64::from(r.x)).or(tabs.first())?;
        let after = x >= f64::from(r.x + r.width / 2);
        let pages = self.pages_in_front();
        let at = |key: u32| pages.iter().position(|&page| page == key);
        let (from, to) = (at(id)?, at(over)? + usize::from(after));
        if to == from || to == from + 1 {
            return None;
        }
        let width = self.px(2.).max(1);
        let line = Rect { x: if after { r.x + r.width } else { r.x - self.px(GAP) } + (self.px(GAP) - width) / 2, y: r.y, width, height: r.height - self.px(TOP) };
        Some((if after { Place::After(over) } else { Place::Before(over) }, line))
    }

    /// Which half of what the card shows the pointer is in, and on which side:
    /// where the browser goes beside the sessions, or a session beside it.
    pub(super) fn half_at(&self, area: Rect, (x, y): (f64, f64)) -> Option<(Side, Rect)> {
        area.contains(x, y).then(|| half(area, (x, y), self.px(6.)))
    }

    pub(super) fn describe_browser(&self, text: &mut String) {
        if let Some(r) = self.tabs.browser {
            let pages = self.browser_pages();
            let flag = |on: bool, word: &str| if on { format!(" {word}") } else { String::new() };
            let works = pages.iter().any(|&key| !self.browsers.agents(key).is_empty());
            let recorded = pages.iter().any(|&key| self.browsers.recording(key));
            let _ = writeln!(text, "tab-browser strip {r} {} {}{}{}", self.browser_seen().word(), pages.len(), flag(works, "at-work"), flag(recorded, "recording"));
            if let Some(cross) = self.browser_cross() {
                let _ = writeln!(text, "button browser-tab.close {cross}");
            }
        }
        if !self.head_shows() {
            return;
        }
        let slot = self.browsers.slot;
        let _ = writeln!(text, "browser-head {} {}", slot.map_or(0, |slot| slot.page), self.head.rect);
        for &(key, r) in &self.head.pages {
            let front = if slot.is_some_and(|slot| slot.key == key) { "front" } else { "back" };
            let _ = writeln!(text, "page-tab {key} {r} {front} {}", self.page_tab_title(key));
            if self.pictured(key) {
                let _ = writeln!(text, "page-icon {key} {}", self.icon_on(r));
            }
        }
        for (button, r) in self.head_buttons() {
            let words = match button {
                Button::PageProfile(key) => self.profile_words(key),
                Button::BrowserMore => format!(" +{}", self.head.more.len()),
                Button::BrowserBeside if self.browser_is_beside() => " beside".into(),
                Button::PageLook(key) if let Some(look) = self.page_look(key) => format!(" {look}"),
                _ if self.lit.get() == Some(button) => " open".into(),
                _ => String::new(),
            };
            let _ = writeln!(text, "button {} {r}{words}", button.name());
        }
    }
}

/// The half of `area` that the pointer is nearest to, `inset` in from its
/// edges, and on which side that is.
pub(super) fn half(area: Rect, (x, y): (f64, f64), inset: i32) -> (Side, Rect) {
    let (dx, dy) = ((x - f64::from(area.x)) / f64::from(area.width) - 0.5, (y - f64::from(area.y)) / f64::from(area.height) - 0.5);
    let side = match (dx.abs() > dy.abs(), dx > 0.0, dy > 0.0) {
        (true, false, _) => Side::Left,
        (true, true, _) => Side::Right,
        (false, _, false) => Side::Up,
        (false, _, true) => Side::Down,
    };
    let (half_w, half_h) = (area.width / 2, area.height / 2);
    let half = match side {
        Side::Left => Rect { width: half_w, ..area },
        Side::Right => Rect { x: area.x + half_w, width: area.width - half_w, ..area },
        Side::Up => Rect { height: half_h, ..area },
        Side::Down => Rect { y: area.y + half_h, height: area.height - half_h, ..area },
    };
    (side, Rect { x: half.x + inset, y: half.y + inset, width: (half.width - 2 * inset).max(0), height: (half.height - 2 * inset).max(0) })
}

/// The other side of what stands on this one.
pub(super) fn opposite(side: Side) -> Side {
    match side {
        Side::Left => Side::Right,
        Side::Right => Side::Left,
        Side::Up => Side::Down,
        Side::Down => Side::Up,
    }
}

/// How a colour that lets some of the ground through looks on it.
fn over_it(ground: Rgb, face: [u8; 4]) -> Rgb {
    let part = u32::from(face[3]);
    std::array::from_fn(|i| ((u32::from(face[i]) * part + u32::from(ground[i]) * (255 - part)) / 255) as u8)
}

#[cfg(test)]
mod tests {
    use super::super::tests::{drag, glyphs, middle, place, window};
    use super::*;
    use crate::app::renderer;
    use std::collections::BTreeMap;

    const WIDE: (usize, usize) = (1600, 900);

    /// Orbit with Terminals 1 and 2, and a browser with these pages in front.
    fn with_pages(numbers: &[u32], size: (usize, usize)) -> (Bar, Vec<u32>) {
        let mut bar = window(&[1, 2], size);
        let keys: Vec<u32> = numbers.iter().map(|&number| bar.open_page(number, 1, Opening::Tab).0).collect();
        for (&number, name) in numbers.iter().zip(["Docs", "Weather", "Login", "Settings"].iter().cycle()) {
            bar.browsers.set_title(number, name, None);
        }
        bar.measure(&mut glyphs(1.0));
        bar.look_at(*keys.last().unwrap());
        (bar, keys)
    }

    /// The tabs of the strip, told apart from those of the pages.
    fn strip(bar: &Bar) -> Vec<String> {
        let words = |line: &str| line.split(' ').take(2).collect::<Vec<_>>().join(" ");
        bar.describe().lines().filter(|line| line.starts_with("tab ") || line.starts_with("tab-browser ")).map(words).collect()
    }

    fn stands(bar: &Bar) -> Option<&'static str> {
        bar.browsers.slot.map(|slot| if slot.side.is_some() { "beside" } else { "alone" })
    }

    #[test]
    fn a_project_has_one_browser_tab_and_its_pages_have_theirs_in_a_head_over_the_page() {
        let (mut bar, keys) = with_pages(&[700, 701, 702], WIDE);
        assert_eq!(strip(&bar), ["tab 1", "tab 2", "tab-browser strip"]);
        let scene = bar.describe();
        assert!(scene.contains(" front 3\n") && !scene.contains(" divider "), "{scene}");
        // The sessions' tabs stay where they are, and the head is the page's.
        let (area, slot) = (bar.main_area(), bar.browsers.slot.unwrap());
        let head = place(&bar, "browser-head 702").unwrap();
        assert_eq!(head, Rect { height: 36, ..area });
        assert_eq!(slot.page_rect(), Rect { y: area.y + 36, height: area.height - 36, ..area });
        assert!(bar.panes().is_empty() && bar.selection() == Some(keys[2]) && bar.focus() == Some(1));
        assert_eq!(bar.page_tabs().iter().map(|&(key, _)| key).collect::<Vec<_>>(), keys);
        for (key, r) in bar.page_tabs().to_vec() {
            let front = if key == keys[2] { "front" } else { "back" };
            assert!(scene.contains(&format!("\npage-tab {key} {r} {front} {}\n", bar.name(key))), "{scene}");
            assert_eq!((bar.browser_at(middle(r).0, middle(r).1), bar.tab_at(middle(r).0, middle(r).1)), (Some((key, false)), None));
        }
        // Its tab leads to the page that was in front of it last.
        let tab = place(&bar, "tab-browser strip").unwrap();
        bar.look_at(keys[0]);
        bar.look_at(2);
        assert_eq!((stands(&bar), bar.panes().len()), (None, 1));
        assert!(bar.describe().contains(&format!("\ntab-browser strip {tab} back 3\n")) && place(&bar, "browser-head 700").is_none());
        assert_eq!(bar.browser_at(middle(tab).0, middle(tab).1), Some((keys[0], true)));
        // The session that the keys were in last is its tab's as before.
        bar.look_at(keys[0]);
        assert_eq!((bar.selection(), bar.session_in_front()), (Some(keys[0]), Some(2)));
        // The last page gone, there is no browser and no tab of one.
        for number in [700, 701, 702] {
            bar.browsers.close(number);
        }
        bar.lay_out(WIDE, 1.0);
        assert_eq!((strip(&bar), bar.panes().len(), bar.head_buttons()), (vec!["tab 1".into(), "tab 2".to_owned()], 1, Vec::new()));
    }

    #[test]
    fn the_browsers_tab_is_its_globe_alone_where_the_sessions_need_the_room_and_never_goes() {
        let ids: Vec<u32> = (1..=9).collect();
        let mut bar = window(&ids, (1600, 900));
        bar.open_page(700, 1, Opening::Tab);
        for width in (560..=1600).rev().step_by(40) {
            bar.lay_out((width, 900), 1.0);
            let tab = place(&bar, "tab-browser strip").unwrap();
            let strip = bar.strip();
            assert!(tab.x >= strip.x && tab.x + tab.width <= strip.x + strip.width, "{width}: {tab:?} in {strip:?}");
            assert!(tab.width == 34 || tab.width == bar.browser_tab_wide(), "{width}: {tab:?}");
            // The cross is there with the name, and the tab stands after the
            // others.
            assert_eq!(place(&bar, "button browser-tab.close").is_some(), tab.width > 34, "{width}");
            let last = bar.describe().lines().filter(|line| line.starts_with("tab ")).filter_map(|line| line.split(' ').nth(2)?.parse::<i32>().ok()).max();
            assert!(last.is_none_or(|x| x < tab.x), "{width}");
        }
    }

    #[test]
    fn the_buttons_of_the_head_stand_in_one_order_and_close_and_the_whole_window_stay_longest() {
        let (mut bar, keys) = with_pages(&[700, 701, 702, 703], WIDE);
        let front = keys[3];
        let order = ["browser.new".to_owned(), format!("{front}.page-look"), format!("{front}.page-profile"), format!("{front}.page-menu"), "browser.beside".into(), "browser.fill".into(), "browser.close".into()];
        bar.browsers.set_state(703, "{\"profile\":\"Work\"}");
        assert!(bar.name_profiles(vec![("Work".into(), "Work".into(), Some([200, 80, 40]))]));
        bar.measure(&mut glyphs(1.0));
        let mut least = BTreeMap::new();
        for width in (160..=1400).rev().step_by(10) {
            let rect = Rect { x: 200, y: 52, width, height: 36 };
            let head = bar.arranged_head(front, rect);
            let mut buttons: Vec<(Button, Rect)> = head.buttons.clone();
            buttons.sort_by_key(|(_, r)| r.x);
            let names: Vec<String> = buttons.iter().map(|(button, _)| button.name()).filter(|name| name != "browser.more").collect();
            let places: Vec<usize> = names.iter().map(|name| order.iter().position(|one| one == name).unwrap_or_else(|| panic!("{width}: {name}"))).collect();
            assert!(places.is_sorted(), "{width}: {names:?}");
            for name in names {
                least.insert(name, width);
            }
            // Nothing lies over another, or outside of the head.
            let mut all: Vec<Rect> = head.pages.iter().map(|&(_, r)| r).chain(buttons.iter().map(|&(_, r)| r)).collect();
            all.sort_by_key(|r| r.x);
            assert!(all.windows(2).all(|two| two[0].x + two[0].width <= two[1].x), "{width}: {all:?}");
            assert!(all.iter().all(|r| r.x >= rect.x && r.x + r.width <= rect.x + rect.width), "{width}: {all:?}");
            // The page in front has a tab, whatever room there is, and those
            // without one are counted.
            assert!(head.pages.iter().any(|&(key, _)| key == front), "{width}");
            assert_eq!((head.pages.len() + head.more.len(), head.rect), (4, rect), "{width}");
            assert_eq!(buttons.iter().any(|&(button, _)| button == Button::BrowserMore), !head.more.is_empty(), "{width}");
        }
        let width = |name: &str| least[name];
        let kept = ["browser.new", "browser.close", "browser.fill", "browser.beside", &order[3], &order[2], &order[1]].map(width);
        assert!(kept.is_sorted() && kept[1] < kept[2] && kept[2] < kept[3] && kept[3] < kept[4], "{least:?}");
    }

    #[test]
    fn the_browser_stands_beside_the_session_as_long_as_the_person_wants_it_there() {
        let (mut bar, keys) = with_pages(&[700, 701], WIDE);
        let (key, area) = (keys[1], bar.main_area());
        // By itself it never splits what is in sight.
        assert_eq!((stands(&bar), bar.browser_beside(), bar.can_stand_beside()), (Some("alone"), false, true));
        assert!(bar.stand_browser(true, None) && !bar.stand_browser(true, None));
        assert_eq!((stands(&bar), bar.panes().len(), bar.selection()), (Some("beside"), 1, Some(key)));
        let (slot, session) = (bar.browsers.slot.unwrap(), bar.panes()[0].part);
        assert!(slot.side == Some(Side::Right) && session.x == area.x && session.x + session.width <= slot.frame.x && slot.frame.x + slot.frame.width == area.x + area.width, "{slot:?} {session:?}");
        let scene = bar.describe();
        assert!(scene.contains(" beside\n") && scene.contains("\nbrowser-divider "), "{scene}");
        assert_eq!((bar.pane_in(Side::Left), bar.pane_in(Side::Right)), (Some(1), None));
        // Which of the two has the keys is seen by the tabs.
        let seen = |bar: &Bar| (bar.browser_seen(), bar.session_seen(bar.selection() == Some(1), &[1]));
        assert_eq!(seen(&bar), (Seen::Front, Seen::Shown));
        bar.look_at(1);
        assert_eq!((seen(&bar), stands(&bar), bar.pane_in(Side::Right)), ((Seen::Shown, Seen::Front), Some("beside"), Some(key)));
        // Another session of the project leaves it there.
        bar.look_at(2);
        assert_eq!((stands(&bar), bar.panes()[0].id, bar.browsers.slot.unwrap().key), (Some("beside"), 2, key));
        // And so does the end of the one it stood beside.
        bar.sidebar.rows.retain(|row| *row != Node::Terminal(2));
        bar.projects.workspaces[0].terminals.retain(|&id| id != 2);
        bar.projects.index();
        bar.look_at(1);
        assert_eq!((stands(&bar), bar.panes()[0].id), (Some("beside"), 1));
        // Where there is no room for both, it is a tab, and stands beside
        // again as there is.
        bar.lay_out((420, 300), 1.0);
        assert_eq!((stands(&bar), bar.browser_beside(), place(&bar, "button browser.beside")), (None, true, None));
        bar.look_at(key);
        assert_eq!((stands(&bar), bar.panes().len()), (Some("alone"), 0));
        bar.lay_out(WIDE, 1.0);
        assert_eq!((stands(&bar), bar.panes().len()), (Some("beside"), 1));
        assert!(bar.stand_browser(false, None));
        assert_eq!((stands(&bar), bar.panes().len(), bar.selection()), (Some("alone"), 0, Some(key)));
    }

    #[test]
    fn another_project_has_a_browser_of_its_own_and_one_without_pages_none() {
        let mut bar = Bar::new(Shared::default());
        bar.sidebar.rows = (1..=3).map(Node::Terminal).collect();
        bar.projects.preview([(1, "/Code/orbit"), (2, "/Code/atlas"), (3, "/Code/notes")].into_iter().map(|(id, folder)| (id, id, folder.into())));
        bar.look_at(1);
        bar.lay_out(WIDE, 1.0);
        let (orbit, _) = bar.open_page(700, 1, Opening::Tab);
        let (atlas, _) = bar.open_page(701, 2, Opening::Tab);
        bar.look_at(orbit);
        assert!(bar.stand_browser(true, None) && stands(&bar) == Some("beside"));
        bar.look_at(2);
        assert_eq!((stands(&bar), bar.browser_pages(), bar.browser_beside()), (None, vec![atlas], false));
        bar.look_at(atlas);
        assert_eq!((stands(&bar), bar.session_in_front()), (Some("alone"), Some(2)));
        bar.look_at(3);
        assert_eq!((strip(&bar), bar.page_of_tab()), (vec!["tab 3".to_owned()], None));
        // The first has it beside its session still.
        bar.look_at(1);
        assert_eq!((stands(&bar), bar.browsers.slot.unwrap().key), (Some("beside"), orbit));
    }

    #[test]
    fn pages_of_agents_open_behind_what_is_in_sight_and_one_opened_from_a_page_beside_that() {
        let mut bar = window(&[1, 2], WIDE);
        let titles = |bar: &Bar| bar.browser_pages();
        let (first, _) = bar.open_page(700, 1, Opening::Agent);
        bar.lay_out(WIDE, 1.0);
        assert_eq!((bar.selection(), stands(&bar), strip(&bar).len()), (Some(1), None, 3));
        bar.look_at(first);
        // Another one of an agent's leaves the page that is shown.
        let (second, _) = bar.open_page(701, 2, Opening::Agent);
        bar.lay_out(WIDE, 1.0);
        assert_eq!((bar.selection(), bar.browsers.slot.unwrap().key, titles(&bar)), (Some(first), first, vec![first, second]));
        // What a page opens stands right after it, and is of the same session.
        let (popup, _) = bar.open_page(702, first, Opening::After(first));
        assert_eq!((titles(&bar), bar.browsers.opener(popup)), (vec![first, popup, second], Some(1)));
        // Beside the session it shows the same page too.
        assert!(bar.stand_browser(true, None));
        bar.look_at(1);
        let (_, _) = bar.open_page(703, 1, Opening::Agent);
        bar.lay_out(WIDE, 1.0);
        assert_eq!((bar.selection(), bar.browsers.slot.unwrap().key), (Some(1), first));
    }

    #[test]
    fn the_browser_is_dragged_beside_the_session_and_back_and_its_pages_to_another_order() {
        let (mut bar, keys) = with_pages(&[700, 701, 702], WIDE);
        let (area, tab) = (bar.main_area(), middle(place(&bar, "tab-browser strip").unwrap()));
        let left = (f64::from(area.x + 30), f64::from(area.y + area.height / 2));
        assert_eq!(drag(&mut bar, keys[2], left, true), (Vec::new(), Some(keys[2])));
        assert_eq!((stands(&bar), bar.browsers.slot.unwrap().side), (Some("beside"), Some(Side::Left)));
        // Where it stands it stays, and let go of over the strip it is a tab.
        bar.start_drag(keys[2], left, true);
        assert!(bar.drag.unwrap().drop.is_none());
        bar.cancel_drag();
        let below = (f64::from(area.x + area.width / 2), f64::from(area.y + area.height - 20));
        drag(&mut bar, keys[2], below, true);
        assert_eq!(bar.browsers.slot.unwrap().side, Some(Side::Down));
        assert_eq!(drag(&mut bar, keys[2], tab, true), (Vec::new(), Some(keys[2])));
        assert_eq!((stands(&bar), bar.browser_beside()), (Some("alone"), false));
        // A session let go of over it stands on that side, and it on the other.
        assert_eq!(drag(&mut bar, 2, left, true), (Vec::new(), Some(2)));
        bar.look_at(2);
        assert_eq!((bar.browsers.slot.unwrap().side, bar.panes()[0].id), (Some(Side::Right), 2));
        bar.look_at(keys[2]);
        // A page goes before the first, and nowhere where it is already.
        let tabs = bar.page_tabs().to_vec();
        let first = tabs[0].1;
        let before = (f64::from(first.x + 4), middle(first).1);
        assert_eq!(drag(&mut bar, keys[2], before, false), (Vec::new(), Some(keys[2])));
        assert_eq!(bar.browser_pages(), [keys[2], keys[0], keys[1]]);
        let tabs = bar.page_tabs().to_vec();
        bar.start_drag(keys[2], middle(tabs[0].1), false);
        assert!(bar.drag.unwrap().drop.is_none());
        bar.cancel_drag();
    }

    #[test]
    fn a_file_over_both_leaves_nothing_of_the_browser_to_press_but_its_tab() {
        let (mut bar, keys) = with_pages(&[700, 701], WIDE);
        assert!(bar.stand_browser(true, None));
        let close = middle(place(&bar, "button browser.close").unwrap());
        assert_eq!(bar.button_at(close.0, close.1), Some(Button::BrowserClose));
        let file = documents::Document { key: 9, review: false, pull: false, path: "/Code/orbit/README.md".into(), edited: false, active: true, split: None };
        bar.set_documents(vec![file]);
        bar.lay_out(WIDE, 1.0);
        let slot = bar.browsers.slot.unwrap();
        assert_eq!((bar.button_at(close.0, close.1), bar.browser_at(close.0, close.1)), (None, None));
        assert!(slot.divider.width > 0 && bar.page_in_sight().is_none() && bar.page_tabs().is_empty());
        assert_eq!(bar.browser_seen(), Seen::Back);
        let tab = middle(place(&bar, "tab-browser strip").unwrap());
        assert_eq!(bar.browser_at(tab.0, tab.1), Some((keys[1], true)));
    }

    #[test]
    fn a_page_has_the_picture_of_its_site_on_its_tab_and_no_other_tab_has_it() {
        const RED: &str = "2 2 /wAA//8AAP//AAD//wAA/w==";
        const BLUE: &str = "1 1 AAD//w==";
        let theme = Theme::named("dark").unwrap();
        let drawn = |bar: &Bar| {
            let mut marks = Vec::new();
            bar.page_pictures(&theme, &mut marks);
            let pictures = marks.iter().filter_map(|mark| match mark {
                &Mark::Picture { key, x, y, width, height } => Some((key, Rect { x, y, width: width.into(), height: height.into() })),
                _ => None,
            });
            pictures.collect::<Vec<_>>()
        };
        let named = |bar: &Bar, key: u32| place(bar, &format!("page-icon {key}"));
        let (mut bar, keys) = with_pages(&[700, 701], WIDE);
        assert!(drawn(&bar).is_empty() && named(&bar, keys[0]).is_none());
        bar.browsers.set_icon(700, RED);
        let picture = bar.browsers.icon(keys[0]).unwrap();
        let (tab, place) = (bar.page_tabs()[0].1, named(&bar, keys[0]).unwrap());
        let [(key, r)] = drawn(&bar)[..] else { panic!("{:?}", drawn(&bar)) };
        assert!(key == picture && renderer::has_picture(picture) && named(&bar, keys[1]).is_none());
        assert!(r.width == 14 && r.height == 14 && r.x >= tab.x && r.x + r.width <= tab.x + 29 && place.contains(f64::from(r.x + 7), f64::from(r.y + 7)), "{r:?} on {tab:?}");
        // The same again is the same, and another one takes its place.
        bar.browsers.set_icon(700, RED);
        assert_eq!(bar.browsers.icon(keys[0]), Some(picture));
        bar.browsers.set_icon(700, BLUE);
        let blue = bar.browsers.icon(keys[0]).unwrap();
        assert!(blue != picture && renderer::has_picture(blue) && !renderer::has_picture(picture));
        // What is no picture is none, and the tab has the globe.
        for broken in ["2 2 AAD//w==", "0 0 ", "9000 1 AAD//w==", "1 1", "x", ""] {
            bar.browsers.set_icon(700, BLUE);
            bar.browsers.set_icon(700, broken);
            assert_eq!((bar.browsers.icon(keys[0]), drawn(&bar).len()), (None, 0), "{broken:?}");
        }
        // The dot of an agent that works there lies over it.
        bar.browsers.set_icon(700, BLUE);
        bar.browsers.set_activity(700, vec![1], false);
        let mut marks = Vec::new();
        bar.page_pictures(&theme, &mut marks);
        assert!(matches!(marks[..], [Mark::Picture { .. }, _, _]));
        // While it is recorded the red dot stands there, and in Private the hat.
        bar.browsers.set_activity(700, Vec::new(), true);
        assert!(drawn(&bar).is_empty() && named(&bar, keys[0]).is_none());
        bar.browsers.set_activity(700, Vec::new(), false);
        bar.browsers.set_state(700, r#"{"profile":"private"}"#);
        assert!(drawn(&bar).is_empty() && bar.browsers.icon(keys[0]).is_none());
        bar.browsers.set_state(700, r#"{"profile":"default"}"#);
        assert_eq!(drawn(&bar).len(), 1);
        // Behind a session there is no page to have it on, and with the page
        // it is gone.
        bar.look_at(1);
        assert!(drawn(&bar).is_empty());
        let blue = bar.browsers.icon(keys[0]).unwrap();
        bar.browsers.close(700);
        assert!(!renderer::has_picture(blue));
    }

    #[test]
    fn a_pages_tab_says_its_port_only_where_that_tells_it_from_another_of_the_same_name() {
        let (mut bar, keys) = with_pages(&[700, 701, 702], WIDE);
        let titles = |bar: &Bar| keys.iter().map(|&key| bar.page_tab_title(key).into_owned()).collect::<Vec<_>>();
        bar.browsers.set_title(700, "Harbour", Some(4173));
        bar.browsers.set_title(701, "Lights", Some(4173));
        bar.browsers.set_title(702, "Tides", None);
        bar.lay_out(WIDE, 1.0);
        assert_eq!(titles(&bar), ["Harbour", "Lights", "Tides"]);
        // Under the pointer it says it always.
        let tip = |bar: &Bar, at: usize| bar.browser_tip(middle(bar.page_tabs()[at].1).0, middle(bar.page_tabs()[at].1).1).unwrap();
        assert!(tip(&bar, 0).starts_with("Harbour · 4173") && tip(&bar, 2).starts_with("Tides"), "{} {}", tip(&bar, 0), tip(&bar, 2));
        bar.browsers.set_title(701, "Harbour", Some(3000));
        bar.browsers.set_title(702, "Harbour", None);
        bar.lay_out(WIDE, 1.0);
        assert_eq!(titles(&bar), ["Harbour · 4173", "Harbour · 3000", "Harbour"]);
        // Two of one server are told apart by no port.
        for number in [700, 701, 702] {
            bar.browsers.set_title(number, "Harbour", Some(4173));
        }
        bar.lay_out(WIDE, 1.0);
        assert_eq!(titles(&bar), ["Harbour"; 3]);
        // In little room the name goes before the port, but for a few letters.
        bar.browsers.set_title(700, "Harbour lights at night", Some(4173));
        bar.browsers.set_title(701, "Harbour lights at night", Some(3000));
        let drawn = |bar: &Bar, width: i32| {
            let mut marks = Vec::new();
            bar.draw_page_title(keys[0], Rect { x: 0, y: 0, width, height: 26 }, TITLE, [0; 3], &mut marks);
            marks.iter().filter_map(|mark| if let Mark::Label { text, .. } = mark { Some(text.to_string()) } else { None }).collect::<String>()
        };
        let whole = bar.wide(TITLE, "Harbour lights at night · 4173");
        assert_eq!(drawn(&bar, whole), "Harbour lights at night · 4173");
        let (some, little) = (drawn(&bar, whole * 2 / 3), drawn(&bar, bar.wide(TITLE, "Ha… · 4173")));
        assert!(some.starts_with("Harbour ") && some.ends_with("… · 4173"), "{some:?}");
        assert!(little.starts_with("Harb") && little.ends_with('…'), "{little:?}");
        // It is cut at a letter, and not before the word that has no room.
        bar.browsers.set_title(701, "Tides", Some(3000));
        let cut = drawn(&bar, bar.wide(TITLE, "Harbour lig…"));
        assert_eq!(cut, "Harbour lig…");
    }

    #[test]
    fn the_page_after_the_one_that_closes_comes_in_its_place_or_the_one_before_it() {
        let (bar, keys) = with_pages(&[700, 701, 702], WIDE);
        let after = |key: usize, leaving: &[usize]| bar.page_after(keys[key], &leaving.iter().map(|&at| keys[at]).collect::<Vec<_>>());
        assert_eq!((after(0, &[0]), after(1, &[1]), after(2, &[2])), (Some(keys[1]), Some(keys[2]), Some(keys[1])));
        assert_eq!((after(1, &[1, 2]), after(0, &[0, 1, 2])), (Some(keys[0]), None));
    }
}

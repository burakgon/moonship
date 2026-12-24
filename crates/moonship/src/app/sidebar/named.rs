//! What stands under the list, fixed (0.30): a one-point rule, then the
//! named rows, Pull Requests and Scheduled Tasks, each an icon and its name
//! with what its number means in words at its right; then the foot's line,
//! Settings with its gear at the left and the computer in front at the
//! right. A named row stands from the first use of its page on, until the
//! person hides it; before that the page is in the menu bar's Go and in
//! Search. The bell stands in the head. Nothing of the list is ever drawn
//! under any of them: the list has its box, and ends above them.
use super::list::Action;
use super::*;
use crate::app::menus::Command;

/// The height of a named row, of the foot's line, and the air between the
/// rule and what stands above and under it, in points.
const ROW: f64 = 28.;
const FOOT: f64 = 36.;
const AIR: f64 = 6.;
/// A window lower than this, in points, keeps the list's room: its named
/// rows give way, as the menu bar and Search still reach their pages. The
/// foot's line never does.
const LOWEST: f64 = 420.;

/// A page a named row opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    PullRequests,
    Tasks,
}

impl Page {
    pub const ALL: [Page; 2] = [Page::PullRequests, Page::Tasks];

    /// Its word in the settings and in the window's scene.
    pub fn word(self) -> &'static str {
        crate::settings::SIDEBAR_ROWS[self as usize]
    }

    /// What its row says.
    pub fn name(self) -> &'static str {
        match self {
            Page::PullRequests => "Pull Requests",
            Page::Tasks => "Scheduled Tasks",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Page::PullRequests => Icon::PullRequest,
            Page::Tasks => Icon::Clock,
        }
    }

    /// The command its row runs: what the menu bar's item of it does.
    pub fn command(self) -> Command {
        match self {
            Page::PullRequests => Command::PullRequests,
            Page::Tasks => Command::ScheduledTasks,
        }
    }

    pub(super) fn action(self) -> Action {
        match self {
            Page::PullRequests => Action::PullRequests,
            Page::Tasks => Action::Tasks,
        }
    }

    pub(crate) fn of(action: &Action) -> Option<Page> {
        match action {
            Action::PullRequests => Some(Page::PullRequests),
            Action::Tasks => Some(Page::Tasks),
            _ => None,
        }
    }

    /// Its tooltip: its name with the key a person gave it; none where it
    /// has no key, as the row says its name already.
    pub fn tip(self) -> Option<String> {
        let key = crate::app::shortcuts::label(self.command());
        (!key.is_empty()).then(|| format!("{} ({key})", self.name()))
    }
}

/// What the named rows show, as the window tells it.
#[derive(Debug, Clone, PartialEq)]
pub struct Rows {
    /// Which the person did not hide, as the settings say: in `Page::ALL`'s
    /// order.
    pub shown: [bool; 2],
    /// Whose page was used here before, in the same order.
    pub used: [bool; 2],
    /// The page open now: its row is lit.
    pub open: Option<Page>,
    /// What each says at its right, in `Page::ALL`'s order, and whether in
    /// the waiting colour: "1 needs you", "12", "next 18:00". Empty where
    /// nothing is known.
    pub words: [(String, Tone); 2],
}

/// The ink of what a named row says at its right.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tone {
    #[default]
    Plain,
    /// Something waits on the person: "1 needs you".
    Waits,
    /// Something failed: "1 failed" (0.31).
    Failed,
}

impl Default for Rows {
    fn default() -> Self {
        Rows { shown: [true; 2], used: [false; 2], open: None, words: Default::default() }
    }
}

impl Rows {
    /// Whether a page's row stands: it was used, and is not hidden by hand,
    /// which holds whatever is used after.
    pub fn stands(&self, page: Page) -> bool {
        self.used[page as usize] && self.shown[page as usize]
    }

    /// Tells what a row says at its right: whether that changes it.
    pub fn tell(&mut self, page: Page, words: String, waits: bool) -> bool {
        self.tell_in(page, words, if waits { Tone::Waits } else { Tone::Plain })
    }

    /// Tells what a row says at its right, in its tone.
    pub fn tell_in(&mut self, page: Page, words: String, tone: Tone) -> bool {
        let said = &mut self.words[page as usize];
        if *said == (words.clone(), tone) {
            return false;
        }
        *said = (words, tone);
        true
    }
}

/// Where the pages used are kept, beside what else the list keeps: a line
/// for each, by its word.
fn used_path() -> Option<std::path::PathBuf> {
    crate::restore::path().map(|path| path.with_file_name("pages-used"))
}

fn used_in(kept: &str) -> [bool; 2] {
    Page::ALL.map(|page| kept.lines().any(|line| line.trim() == page.word()))
}

/// What is kept once `page` was used too: a line more, and every other as
/// it was, also one of a page this version has not; none where it is there.
fn used_with(kept: &str, page: Page) -> Option<String> {
    let lines = kept.lines().map(str::trim).filter(|line| !line.is_empty());
    (!used_in(kept)[page as usize]).then(|| lines.chain([page.word()]).map(|line| format!("{line}\n")).collect())
}

fn kept_used() -> String {
    let kept = used_path().and_then(|path| crate::notifications::read_limited(&path, 4096)).unwrap_or_default();
    String::from_utf8_lossy(&kept).into_owned()
}

/// The pages used before, in `Page::ALL`'s order. The tests never read the
/// person's own.
pub fn used() -> [bool; 2] {
    if cfg!(test) { [false; 2] } else { used_in(&kept_used()) }
}

/// Keeps for good that a page was used: nothing takes it back. Another
/// window of this computer may have kept the other meanwhile.
pub fn keep_used(page: Page) {
    if cfg!(test) {
        return;
    }
    if let Some(path) = used_path()
        && let Some(lines) = used_with(&kept_used(), page)
        && let Err(reason) = crate::restore::write(&path, lines.as_bytes())
    {
        eprintln!("moonship: {}: {reason}", path.display());
    }
}

/// The page a named row opens that is open now, of those the window
/// shows: the Pull Requests page, the Scheduled Tasks page.
pub fn open_page(pulls: bool, tasks: bool) -> Option<Page> {
    if pulls {
        Some(Page::PullRequests)
    } else if tasks {
        Some(Page::Tasks)
    } else {
        None
    }
}

/// What the Scheduled Tasks row says of this computer's tasks: how many of
/// those switched on failed their last run, in red (0.31); else how many
/// run now, else when the next one runs; nothing where none is on.
pub fn tasks_words() -> (String, Tone) {
    use crate::tasks::store::End;
    let book = crate::tasks::store::read();
    let failed = book
        .tasks
        .iter()
        .filter(|task| task.on)
        .filter(|task| crate::tasks::store::history(&task.id).iter().rev().find(|run| run.end != End::Running).is_some_and(|run| run.end == End::Failed))
        .count();
    if failed > 0 {
        return (format!("{failed} failed"), Tone::Failed);
    }
    let running = book.tasks.iter().filter(|task| crate::tasks::run::running(&task.id)).count();
    if running > 0 {
        return (format!("{running} running"), Tone::Plain);
    }
    let Some(next) = book.tasks.iter().filter_map(|task| task.next(&crate::tasks::schedule::Local)).min() else { return (String::new(), Tone::Plain) };
    let now = crate::core::seconds();
    (format!("next {}", crate::plan_stop::clock(now)(u64::try_from(next).unwrap_or(0))), Tone::Plain)
}

impl Bar {
    /// The named rows that stand, in their order.
    pub(super) fn named_pages(&self) -> Vec<Page> {
        if (self.size.1 as f64) < LOWEST * self.scale {
            return Vec::new();
        }
        Page::ALL.into_iter().filter(|page| self.named.stands(*page)).collect()
    }

    /// The foot's line, right over the bar or the window's bottom.
    pub(super) fn foot_line(&self) -> Rect {
        let height = self.px(FOOT);
        Rect { x: self.px(10.), y: self.above() - height, width: self.side() - self.px(20.), height }
    }

    /// The named rows, each with its page.
    pub(super) fn named_rows(&self) -> Vec<(Rect, Page)> {
        let pages = self.named_pages();
        let foot = self.foot_line();
        let height = self.px(ROW);
        let mut y = foot.y - self.px(2.) - height * pages.len() as i32;
        pages
            .into_iter()
            .map(|page| {
                let r = Rect { y, height, ..foot };
                y += height;
                (r, page)
            })
            .collect()
    }

    /// Where the rule stands, a point high, under all that is over it.
    pub(super) fn rule(&self) -> Rect {
        let below = self.named_rows().first().map_or(self.foot_line().y, |(r, _)| r.y);
        let y = below - self.px(AIR / 2.);
        Rect { x: self.px(10.), y, width: self.side() - self.px(20.), height: self.px(1.).max(1) }
    }

    /// What stays fixed under the list starts here: the rule with its air.
    /// The list of a window of its own has none of it, and ends where the
    /// card beside it does.
    pub(super) fn fixed_top(&self) -> i32 {
        if self.whole() { self.rule().y - self.px(AIR / 2.) } else { self.above() - self.px(size::EDGE) }
    }

    /// Settings, with its gear and its word, at the foot's start; the
    /// computer in front, with a chevron, at its end. The computer's name
    /// gives way first where the list is narrow.
    pub(super) fn foot_buttons(&self) -> [Rect; 2] {
        let foot = self.foot_line();
        let height = self.px(30.);
        let y = foot.y + (foot.height - height) / 2;
        let settings = Rect { x: foot.x, y, width: self.px(36.) + self.wide(Style::Title, "Settings") + self.px(10.), height };
        let name = self.computer_words();
        // As wide as it is drawn: its name and what it is drawn round
        // with, each rounded as it is drawn.
        let wanted = self.computer_around(false) + self.wide(Style::Message, &name);
        let room = (foot.x + foot.width - (settings.x + settings.width) - self.px(8.)).max(self.px(48.));
        let width = wanted.min(room);
        [settings, Rect { x: foot.x + foot.width - width, y, width, height }]
    }

    /// Where the computer button's mark, name and chevron are in it: the
    /// room round the mark and the chevron tightened where its name has
    /// not all it wants. What it reserves and what it draws are one sum.
    fn computer_insets(tight: bool) -> (f64, f64, f64, f64) {
        if tight { (6., 6., 4., 4.) } else { (10., 8., 6., 8.) }
    }

    /// The pixels of the computer button that are not its name.
    fn computer_around(&self, tight: bool) -> i32 {
        let (lead, gap, tail, end) = Self::computer_insets(tight);
        self.px(lead) + self.px(16.) + self.px(gap) + self.px(tail) + self.px(end + 12.)
    }

    /// The computer button at the foot, where the list shows it.
    pub fn computers_button(&self) -> Option<Rect> {
        self.named_fixed().into_iter().find(|(_, action)| *action == Action::Computers).map(|(r, _)| r)
    }

    /// The computer's name and its cuts, to be measured: whole, then a
    /// letter shorter at a time with an ellipsis.
    pub(super) fn computer_texts(&self) -> Vec<(Style, String)> {
        name_cuts(&self.computer_words()).into_iter().map(|cut| (Style::Message, cut)).collect()
    }

    /// The name of the computer in front, as its heading says it.
    pub(super) fn computer_words(&self) -> String {
        self.list.groups.iter().find(|group| group.name == self.list.active).map_or_else(|| Group::local().title().to_owned(), |group| group.title().to_owned())
    }

    /// What a computer is called wherever it is named, as its heading in
    /// the list says it.
    pub fn computer_called(&self, name: &str) -> String {
        Group { name: name.to_owned(), ..Group::local() }.title().to_owned()
    }

    /// The bell, in the head, before the filter.
    pub(super) fn bell_rect(&self) -> Rect {
        let filter = self.filter_rect();
        let side = self.toggle().width;
        Rect { x: filter.x - self.px(4.) - side, width: side, ..filter }
    }

    /// What stays fixed of these, where each is pressed.
    pub(super) fn named_fixed(&self) -> Vec<(Rect, Action)> {
        if !self.whole() {
            return Vec::new();
        }
        let mut fixed: Vec<(Rect, Action)> = self.named_rows().into_iter().map(|(r, page)| (r, page.action())).collect();
        let [settings, computer] = self.foot_buttons();
        fixed.push((settings, Action::Settings));
        fixed.push((computer, Action::Computers));
        fixed
    }

    /// Draws a named row, Settings or the computer in front: whether it
    /// was one.
    pub(super) fn named_marks(&self, r: Rect, action: &Action, over: bool, theme: &Theme, p: &mut Paint<'_, '_>) -> bool {
        let c = &theme.chrome;
        let lead = Rect { x: r.x + p.px(10.), width: p.px(16.), ..r };
        if let Some(page) = Page::of(action) {
            if self.named.open == Some(page) {
                p.fill(r, 8., c.focus);
            } else if over {
                p.fill(r, 8., c.hover);
            }
            let lit = over || self.named.open == Some(page);
            p.icon(lead, page.icon(), if lit { c.label } else { c.secondary });
            let x = r.x + p.px(36.);
            let end = r.x + r.width - p.px(10.);
            let name = self.wide(Style::Title, page.name());
            p.text(Rect { x, width: (end - x).min(name + 1), ..r }, page.name(), Style::Title, Align::Start, c.label);
            // What its number means, where the row has room for it: the
            // name never gives way to it.
            let (words, tone) = &self.named.words[page as usize];
            let from = x + name + p.px(10.);
            if !words.is_empty() && self.wide(Style::Message, words) <= end - from {
                let ink = match tone {
                    Tone::Waits => theme.status_label("blocked"),
                    Tone::Failed => theme.status_label("error"),
                    Tone::Plain => c.tertiary,
                };
                p.text(Rect { x: from, width: end - from, ..r }, words, Style::Message, Align::End, ink);
            }
            return true;
        }
        match action {
            Action::Settings => {
                if over {
                    p.fill(r, 8., c.hover);
                }
                p.icon(lead, Icon::Settings, if over { c.label } else { c.secondary });
                p.text(Rect { x: r.x + p.px(36.), width: r.width - p.px(46.), ..r }, "Settings", Style::Title, Align::Start, c.label);
                true
            }
            Action::Computers => {
                if over {
                    p.fill(r, 8., c.hover);
                }
                let ink = if over { c.label } else { c.secondary };
                // The name has all the row's room: first the room round
                // the mark and the chevron is tightened, then the name is
                // cut at its end with an ellipsis. It never goes while a
                // few letters fit: a mark alone tells nobody which
                // computer it is.
                let name = self.computer_words();
                let tight = self.wide(Style::Message, &name) > r.width - self.computer_around(false);
                let (lead, gap, tail, end) = Self::computer_insets(tight);
                let chevron = Rect { x: r.x + r.width - p.px(end + 12.), width: p.px(12.), ..r };
                // The words light under the pointer, and while the menu is
                // open; the mark and the chevron stay quiet beside them.
                p.sized(chevron, Icon::Down, 11., c.secondary);
                let mark = Rect { x: r.x + p.px(lead), width: p.px(16.), ..r };
                let x = mark.x + mark.width + p.px(gap);
                let words = Rect { x, width: chevron.x - p.px(tail) - x, ..r };
                // The longest of its cuts that fits whole: each is drawn
                // once, however the list's edge is dragged.
                let shown = name_cuts(&name).into_iter().find(|cut| self.wide(Style::Message, cut) <= words.width);
                if let Some(shown) = shown {
                    p.text(words, &shown, Style::Message, Align::Start, ink);
                }
                p.icon(mark, Icon::Monitor, c.secondary);
                true
            }
            _ => false,
        }
    }

    /// The rule over what is fixed, and the line and fade at an end of the
    /// list where it goes on past its box.
    pub(super) fn box_marks(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let c = &theme.chrome;
        let (top, bottom) = (self.list_top(), self.list_bottom());
        let (x, width) = (0, self.side() - self.px(1.));
        let line = self.px(1.).max(1);
        let fade = self.px(16.);
        let [r, g, b] = c.window;
        // A short fade of the window's colour from the end inward: the
        // rows go on behind it.
        let steps = 8;
        let mut fading = |from: i32, down: bool| {
            for step in 0..steps {
                let alpha = (255 * (steps - step) / (steps + 1)) as u8;
                let y = if down { from + fade * step / steps } else { from - fade * (step + 1) / steps };
                marks.push(filled(Rect { x, y, width, height: (fade / steps).max(1) }, 0., self.scale, [r, g, b, alpha]));
            }
        };
        let (above, below) = self.list.goes_on();
        if above {
            fading(top + line, true);
        }
        if below {
            fading(bottom - line, false);
        }
        if above {
            marks.push(filled(Rect { x: self.px(10.), y: top, width: self.side() - self.px(20.), height: line }, 0., self.scale, c.edge));
        }
        // The rule is that line itself where nothing stands between the two.
        if below && bottom < self.fixed_top() {
            marks.push(filled(Rect { x: self.px(10.), y: bottom - line, width: self.side() - self.px(20.), height: line }, 0., self.scale, c.edge));
        }
        if self.whole() {
            marks.push(filled(self.rule(), 0., self.scale, c.edge));
        }
    }

    /// Where the bell stands, for its popover to go under.
    pub fn bell_button(&self) -> Option<Rect> {
        (self.listed() && self.whole()).then(|| self.bell_rect())
    }
}

/// A name whole, then cut a letter at a time from its end, each cut with an
/// ellipsis, down to its first letter.
fn name_cuts(name: &str) -> Vec<String> {
    let chars: Vec<char> = name.chars().collect();
    let mut cuts = vec![name.to_owned()];
    for n in (1..chars.len()).rev() {
        let kept: String = chars.iter().take(n).collect();
        let cut = format!("{}…", kept.trim_end());
        if !kept.trim_end().is_empty() && !cuts.contains(&cut) {
            cuts.push(cut);
        }
    }
    cuts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_used_is_kept_once_beside_every_line_that_is_there() {
        for (kept, used) in [("", [false, false]), ("tasks\n", [false, true]), ("pull-requests\ntasks\n", [true, true]), ("pull\nTasks \u{fffd}\n", [false, false])] {
            assert_eq!(used_in(kept), used, "{kept:?}");
        }
        assert_eq!(used_with("", Page::Tasks).as_deref(), Some("tasks\n"));
        // A line of a page this version has not stays.
        assert_eq!(used_with("tasks\nboards", Page::PullRequests).as_deref(), Some("tasks\nboards\npull-requests\n"));
        assert_eq!(used_with("tasks\nboards\n", Page::Tasks), None);
    }

    #[test]
    fn a_row_stands_once_its_page_was_used_and_never_while_it_is_hidden() {
        let mut rows = Rows::default();
        let stand = |rows: &Rows| Page::ALL.map(|page| rows.stands(page));
        assert_eq!(stand(&rows), [false, false]);
        rows.used = [false, true];
        assert_eq!(stand(&rows), [false, true]);
        rows.shown = [true, false];
        assert_eq!(stand(&rows), [false, false]);
        rows.used = [true, true];
        assert_eq!(stand(&rows), [true, false]);
    }
}

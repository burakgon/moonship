//! A list that stays tidy: the rows a person put away stand folded at their
//! project's foot, what the list shows is chosen at its head, and rows are
//! chosen together with ⌘ and Shift. Where a row is put is its computer's;
//! what the list shows and what is chosen are this window's.
use super::list::{Entry, Kind, Quick, State};
use super::*;
use crate::rows::{Mark as Placed, Put, Row};

/// Which rows the list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    All,
    /// Those that ask, failed, have an answer nobody read, or wait for
    /// their plan with nothing to go on without the person.
    NeedsYou,
    /// Those at work, and those that wait for their plan to go on.
    Working,
    /// Those the person looked at since midnight.
    MineToday,
}

impl Filter {
    pub const ALL: [Filter; 4] = [Filter::All, Filter::NeedsYou, Filter::Working, Filter::MineToday];

    pub fn title(self) -> &'static str {
        match self {
            Filter::All => "All",
            Filter::NeedsYou => "Needs You",
            Filter::Working => "Working",
            Filter::MineToday => "Mine Today",
        }
    }

    fn word(self) -> &'static str {
        match self {
            Filter::All => "all",
            Filter::NeedsYou => "needs-you",
            Filter::Working => "working",
            Filter::MineToday => "mine-today",
        }
    }

    pub(super) fn passes(self, state: State, touched: Option<u64>, midnight: u64) -> bool {
        match self {
            Filter::All => true,
            Filter::NeedsYou => matches!(state, State::Waiting | State::Failed | State::Done | State::PlanNeedsYou),
            Filter::Working => matches!(state, State::Working | State::Plan),
            Filter::MineToday => touched.is_some_and(|at| at >= midnight),
        }
    }
}

/// What the list shows, kept for the next window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Seeing {
    pub filter: Filter,
    /// The line of Done rows at a project's foot is not shown either.
    pub hide_done: bool,
    /// A task's workspace with no agent and nothing that runs is not shown.
    pub hide_empty: bool,
}

impl Seeing {
    fn path() -> Option<std::path::PathBuf> {
        crate::restore::path().map(|path| path.with_file_name("list-view"))
    }

    /// What the window before chose; all, where nothing was. The tests
    /// never read the person's own.
    pub fn load() -> Seeing {
        if cfg!(test) {
            return Seeing::default();
        }
        let text = Seeing::path().and_then(|path| crate::notifications::read_limited(&path, 4096)).unwrap_or_default();
        Seeing::read(&String::from_utf8_lossy(&text))
    }

    fn read(text: &str) -> Seeing {
        let mut seeing = Seeing::default();
        for (name, value) in text.lines().filter_map(|line| line.split_once('=')) {
            match (name.trim(), value.trim()) {
                ("filter", word) => seeing.filter = Filter::ALL.into_iter().find(|filter| filter.word() == word).unwrap_or_default(),
                ("hide-done", on) => seeing.hide_done = on == "on",
                ("hide-empty", on) => seeing.hide_empty = on == "on",
                _ => {}
            }
        }
        seeing
    }

    fn text(&self) -> String {
        let on = |on: bool| if on { "on" } else { "off" };
        format!("filter = {}\nhide-done = {}\nhide-empty = {}\n", self.filter.word(), on(self.hide_done), on(self.hide_empty))
    }

    pub fn keep(&self) {
        if cfg!(test) {
            return;
        }
        if let Some(path) = Seeing::path()
            && let Err(reason) = crate::restore::write(&path, self.text().as_bytes())
        {
            eprintln!("moonship: {}: {reason}", path.display());
        }
    }

    /// Whether it shows all there is.
    pub fn all(&self) -> bool {
        *self == Seeing::default()
    }
}

/// The second the day began here, by this computer's clock.
pub fn midnight(now: u64) -> u64 {
    let local = now as i64 + crate::app::new_tab::offset();
    now - local.rem_euclid(24 * 3600) as u64
}

/// When a snoozed row comes back, as a row says it: `18:00` today,
/// `Tomorrow 09:00`, `Fri 09:00`, or a date further on.
pub fn until_words(until: u64, now: u64) -> String {
    let offset = crate::app::new_tab::offset();
    let day = |at: u64| (at as i64 + offset).div_euclid(24 * 3600);
    let local = (until as i64 + offset).rem_euclid(24 * 3600) as u16 / 60;
    let time = crate::notifications::clock(local);
    match day(until) - day(now) {
        0 => time,
        1 => format!("Tomorrow {time}"),
        2..=6 => format!("{} {time}", WEEKDAYS[(day(until) + 4).rem_euclid(7) as usize]),
        _ => {
            let (_, month, date) = civil(day(until));
            format!("{} {date} {time}", MONTHS[month as usize - 1])
        }
    }
}

pub const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
pub const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// The year, month and day of a day counted from 1970-01-01, as Howard
/// Hinnant's `civil_from_days` (public domain) has it.
pub fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// A row as the list lays it out: where it begins, its height, what it is,
/// and whether it is put away to the shelf at its project's foot.
pub(super) struct Seen {
    pub left: f64,
    pub height: f64,
    pub kind: Kind,
    pub shelved: bool,
}

impl Bar {
    /// The rows a workspace has under its project's heading, where the list
    /// shows what `seeing` says: archived ones and those the filter leaves
    /// out are not; those put away go to the shelf.
    pub(super) fn rows_seen(&self, entry: &Entry, rows: Vec<(f64, f64, Kind)>, midnight: u64, seeing: Seeing) -> Vec<Seen> {
        let mut seen = Vec::new();
        // Of the row a Helper stands under: whether it shows, and where.
        let mut owner: Option<bool> = None;
        for (left, height, kind) in rows {
            let of = match kind {
                Kind::Entry(..) => Some((entry.put, entry.state, entry.touched, entry.agents.is_empty() && entry.state == State::Quiet)),
                Kind::Agent(_, _, at) if entry.own => entry.agents.get(at).map(|agent| (agent.put, agent.state, agent.touched, false)),
                // The agents of a task and the Helpers go with their row.
                _ => None,
            };
            if let Some((put, state, touched, empty)) = of {
                let archived = put.is_some_and(|mark| mark.put == Put::Archived);
                let shown = !archived && seeing.filter.passes(state, touched, midnight) && !(seeing.hide_empty && empty);
                // A question snoozed still needs the person: Needs You
                // shows it where it stands.
                let asks = state == State::Waiting && put.is_some_and(|mark| matches!(mark.put, Put::Snoozed(_)));
                let shelved = put.is_some() && !(asks && seeing.filter == Filter::NeedsYou);
                owner = Some(shown && !(shelved && (seeing.hide_done || seeing.filter != Filter::All)));
                if owner == Some(true) {
                    seen.push(Seen { left, height, kind, shelved });
                }
                continue;
            }
            if owner != Some(false) {
                let shelved = seen.last().is_some_and(|last: &Seen| last.shelved);
                seen.push(Seen { left, height, kind, shelved });
            }
        }
        seen
    }

    /// Whether a row of the computer in front is chosen.
    pub(super) fn picked(&self, kind: Kind) -> bool {
        !self.list.picked.is_empty() && self.list.row_of(kind).is_some_and(|row| self.list.picked.contains(&row))
    }

    /// The rows chosen, each by its computer.
    pub fn picks(&self) -> &[(String, Row)] {
        &self.list.picked
    }

    /// Whether a press lands on a place of the list, where a plain one
    /// goes to that place alone.
    pub fn on_place(&self, x: f64, y: f64) -> bool {
        self.place_at(x, y).is_some()
    }

    /// Lets go of the rows chosen: whether any were.
    pub fn let_go(&mut self) -> bool {
        self.list.anchor = None;
        let any = !std::mem::take(&mut self.list.picked).is_empty();
        if any {
            // The bar of the rows chosen goes, and the rows have its room.
            self.lay_out_list();
        }
        any
    }

    /// Chooses the row at a pixel with ⌘, or the rows from the one chosen
    /// last to it with Shift. Whether a row is there.
    pub fn pick_at(&mut self, x: f64, y: f64, range: bool) -> bool {
        let Some(place) = self.place_at(x, y) else { return false };
        let Some(row) = self.list.row_of(place.kind) else { return false };
        let in_order: Vec<(String, Row)> = self.list.places.iter().filter(|place| matches!(place.kind, Kind::Entry(..) | Kind::Agent(..))).filter_map(|place| self.list.row_of(place.kind)).collect();
        match self.list.anchor.clone().filter(|_| range) {
            Some(anchor) => {
                let (from, to) = (in_order.iter().position(|one| *one == anchor), in_order.iter().position(|one| *one == row));
                let (Some(from), Some(to)) = (from, to) else { return true };
                for one in &in_order[from.min(to)..=from.max(to)] {
                    if !self.list.picked.contains(one) {
                        self.list.picked.push(one.clone());
                    }
                }
            }
            None => {
                // The row in front is chosen with it, as a list's first;
                // not an archived one, which the list does not show.
                if self.list.picked.is_empty()
                    && let Some(front) = self.row_in_front().filter(|front| *front != row)
                    && self.mark_of(&front.0, &front.1).is_none_or(|mark| mark.put != Put::Archived)
                {
                    self.list.picked.push(front);
                }
                match self.list.picked.iter().position(|one| *one == row) {
                    Some(at) => drop(self.list.picked.remove(at)),
                    None => self.list.picked.push(row.clone()),
                }
                self.list.anchor = Some(row);
            }
        }
        self.lay_out_list();
        true
    }

    /// The row of what the Main area shows, of the computer in front.
    pub fn row_in_front(&self) -> Option<(String, Row)> {
        let place = self.list.places.iter().find(|place| matches!(place.kind, Kind::Entry(..) | Kind::Agent(..)) && self.in_front(place.kind));
        if let Some(place) = place {
            return self.list.row_of(place.kind);
        }
        // Folded away, it is still known by its workspace.
        let focus = self.selection().filter(|_| self.new_work.is_none())?;
        let ws = self.workspace_id(focus)?.to_owned();
        let group = self.list.groups.iter().find(|group| group.name == self.list.active)?;
        let entry = group.rows.iter().find(|entry| entry.workspace == ws)?;
        let row = match entry.own {
            // A project's own folder is its heading: only an agent of it
            // is a row.
            true => {
                let root = self.root(focus);
                entry.agents.iter().find(|agent| agent.terminal == root)?;
                Row::Terminal(root)
            }
            false if entry.start.is_none() => Row::Workspace(ws),
            false => return None,
        };
        Some((group.name.clone(), row))
    }

    /// Where a row is put, as its computer told it.
    pub fn mark_of(&self, computer: &str, row: &Row) -> Option<Placed> {
        let group = self.list.groups.iter().find(|group| group.name == computer)?;
        group.rows.iter().find_map(|entry| match row {
            Row::Workspace(id) if entry.workspace == *id => entry.put,
            Row::Terminal(id) => entry.agents.iter().find(|agent| agent.terminal == *id).and_then(|agent| agent.put),
            _ => None,
        })
    }

    /// What a row's Mute mutes, and whether it is: a task's workspace,
    /// with all its agents; an agent of a project's own folder alone.
    pub fn muted_of(&self, computer: &str, row: &Row) -> Option<(Row, bool)> {
        let group = self.list.groups.iter().find(|group| group.name == computer)?;
        group.rows.iter().find_map(|entry| match row {
            Row::Workspace(id) if entry.workspace == *id && !entry.own => Some((row.clone(), entry.muted)),
            Row::Terminal(id) => {
                let agent = entry.agents.iter().find(|agent| agent.terminal == *id)?;
                Some(if entry.own { (row.clone(), agent.muted) } else { (Row::Workspace(entry.workspace.clone()), entry.muted) })
            }
            _ => None,
        })
    }

    /// Whether an agent of a row asks the person now: of a task's
    /// workspace, any of its agents and Helpers; of an agent, it or a Helper
    /// it opened.
    pub fn asks(&self, computer: &str, row: &Row) -> bool {
        let Some(group) = self.list.groups.iter().find(|group| group.name == computer) else { return false };
        group.rows.iter().any(|entry| match row {
            Row::Workspace(id) if entry.workspace == *id => {
                entry.state == State::Waiting || entry.agents.iter().any(|agent| agent.state == State::Waiting) || entry.helpers.iter().any(|helper| helper.state == State::Waiting)
            }
            Row::Terminal(id) => entry.agents.iter().any(|agent| agent.terminal == *id && agent.state == State::Waiting) || entry.helpers.iter().any(|helper| helper.under == Some(*id) && helper.state == State::Waiting),
            _ => false,
        })
    }

    /// What a row is called, for what is said of it.
    pub fn row_words(&self, computer: &str, row: &Row) -> String {
        let Some(group) = self.list.groups.iter().find(|group| group.name == computer) else { return String::new() };
        group
            .rows
            .iter()
            .find_map(|entry| match row {
                Row::Workspace(id) if entry.workspace == *id => Some(entry.name.clone()),
                Row::Terminal(id) => entry.agents.iter().find(|agent| agent.terminal == *id).map(|agent| agent.name().to_owned()),
                _ => None,
            })
            .unwrap_or_default()
    }

    /// What the person chose the list shows.
    pub fn seeing(&self) -> Seeing {
        self.list.seeing
    }

    pub fn see(&mut self, seeing: Seeing) {
        if self.list.seeing != seeing {
            self.list.seeing = seeing;
            if self.holds == Holds::Everything {
                seeing.keep();
            }
            self.lay_out(self.size, self.scale);
        }
    }

    /// Shows the rows a project put away, or folds them.
    pub fn shelf(&mut self, computer: &str, project: &str) {
        let one = (computer.to_owned(), project.to_owned());
        if !self.list.shelves.remove(&one) {
            self.list.shelves.insert(one);
        }
        self.lay_out(self.size, self.scale);
    }

    pub(super) fn shelf_open(&self, computer: &str, project: &str) -> bool {
        self.list.shelves.iter().any(|(c, p)| c == computer && p == project)
    }

    /// What the shelf of a project holds: how many are Done, how many
    /// snoozed.
    pub(super) fn shelf_count(&self, group: usize, first: usize) -> (usize, usize) {
        let Some(group) = self.list.groups.get(group) else { return (0, 0) };
        let mut count = (0, 0);
        let mut add = |mark: Option<Placed>| match mark.map(|mark| mark.put) {
            Some(Put::Done) => count.0 += 1,
            Some(Put::Snoozed(_)) => count.1 += 1,
            _ => {}
        };
        let block = group.rows.get(first..).unwrap_or_default();
        let root = block.first().map(|entry| entry.root.clone()).unwrap_or_default();
        for entry in block.iter().take_while(|entry| entry.root == root) {
            if entry.own {
                entry.agents.iter().for_each(|agent| add(agent.put));
            } else {
                add(entry.put);
            }
        }
        count
    }

    /// The words of a shelf: `Done 3 · Snoozed 1`.
    pub(super) fn shelf_words(&self, group: usize, first: usize) -> String {
        let (done, snoozed) = self.shelf_count(group, first);
        let mut words = Vec::new();
        if done > 0 {
            words.push(format!("Done {done}"));
        }
        if snoozed > 0 {
            words.push(format!("Snoozed {snoozed}"));
        }
        words.join(" · ")
    }

    /// The buttons over each row that can be put away: Snooze, then Done,
    /// at its right end.
    pub(super) fn quick_places(&self, places: &[list::Place]) -> Vec<list::Place> {
        let px = |n: f64| (n * self.scale).round() as i32;
        let mut quick = Vec::new();
        for place in places {
            let (group, row, at) = match place.kind {
                Kind::Entry(group, row) => (group, row, None),
                Kind::Agent(group, row, at) => (group, row, Some(at)),
                _ => continue,
            };
            // A task with several agents is put away by its own row.
            if at.is_some() && self.list.entry(place.kind).is_some_and(|(_, entry)| !entry.own) {
                continue;
            }
            if self.list.row_of(place.kind).is_none() || self.list.groups.get(group).is_none_or(|group| !group.connected()) {
                continue;
            }
            let square = px(22.);
            let upper = if place.rect.height > px(36.) { place.rect.y + px(2.) } else { place.rect.y + (place.rect.height - square) / 2 };
            let end = place.rect.x + place.rect.width - px(6.);
            for (n, quick_kind) in [Quick::Done, Quick::Snooze].into_iter().enumerate() {
                let rect = Rect { x: end - square * (n as i32 + 1) - px(2.) * n as i32, y: upper, width: square, height: square };
                quick.push(list::Place { rect, kind: Kind::Quick(group, row, at, quick_kind) });
            }
        }
        quick
    }

    /// Where the button that snoozes a row is, while the row is in sight.
    pub fn snooze_button(&self, computer: &str, row: &Row) -> Option<Rect> {
        let (top, bottom) = (self.list_top(), self.list_bottom());
        let place = self.list.places.iter().find(|place| {
            matches!(place.kind, Kind::Quick(_, _, _, Quick::Snooze))
                && Bar::quick_row(place.kind).and_then(|kind| self.list.row_of(kind)).is_some_and(|(of, at)| of == computer && at == *row)
        })?;
        Some(place.rect).filter(|r| self.listed() && r.y >= top && r.y + r.height <= bottom)
    }

    /// The row a button stands over.
    pub(super) fn quick_row(kind: Kind) -> Option<Kind> {
        match kind {
            Kind::Quick(group, row, at, _) => Some(at.map_or(Kind::Entry(group, row), |at| Kind::Agent(group, row, at))),
            _ => None,
        }
    }

    /// The filter's button at the list's head, left of the button that puts
    /// the list away: wider with the filter's name while one is chosen.
    pub(super) fn filter_rect(&self) -> Rect {
        let toggle = self.toggle();
        let words = if self.list.seeing.all() { 0 } else { self.wide(Style::Note, self.filter_words()) + self.px(8.) };
        let width = toggle.width + words;
        Rect { x: toggle.x - self.px(4.) - width, width, ..toggle }
    }

    /// What the filter's button says while the list shows less than all.
    pub(super) fn filter_words(&self) -> &'static str {
        let seeing = self.list.seeing;
        match seeing.filter {
            Filter::All if seeing.hide_done && seeing.hide_empty => "Less",
            Filter::All if seeing.hide_done => "No Done",
            Filter::All => "Less",
            filter => filter.title(),
        }
    }

    pub(super) fn filter_marks(&self, rect: Rect, over: bool, theme: &Theme, p: &mut Paint<'_, '_>) {
        let c = &theme.chrome;
        let chosen = !self.list.seeing.all();
        if over || chosen {
            p.fill(rect, 8., if chosen { tint(theme.accent(), if over { 0x38 } else { 0x22 }) } else { c.hover });
        }
        let ink = if chosen { theme.accent() } else if over { c.label } else { c.secondary };
        let icon = Rect { width: rect.height, ..rect };
        p.icon(icon, Icon::Filter, ink);
        if chosen {
            let x = icon.x + icon.width - self.px(4.);
            p.text(Rect { x, width: rect.x + rect.width - x - self.px(6.), ..rect }, self.filter_words(), Style::Note, Align::Start, ink);
        }
    }

    /// The lines the window's tests read of what is tidy.
    pub(super) fn describe_tidy(&self, out: &mut String) {
        use std::fmt::Write as _;
        if !self.listed() {
            return;
        }
        let seeing = self.list.seeing;
        if self.whole() {
            let _ = writeln!(out, "button list-filter {} {} {} {}", self.filter_rect(), seeing.filter.word(), if seeing.hide_done { "hide-done" } else { "-" }, if seeing.hide_empty { "hide-empty" } else { "-" });
        }
        for place in &self.list.places {
            let rect = place.rect;
            match place.kind {
                Kind::Shelf(group, first) => {
                    let Some((g, entry)) = self.list.entry(place.kind) else { continue };
                    let how = if self.shelf_open(&g.name, &entry.root) { "open" } else { "folded" };
                    let _ = writeln!(out, "list-shelf {}.{} {rect} {how} {}", g.name, entry.project.replace(char::is_whitespace, "_"), self.shelf_words(group, first));
                }
                Kind::Entry(..) | Kind::Agent(..) => {
                    let Some((computer, row)) = self.list.row_of(place.kind) else { continue };
                    let mark = self.mark_of(&computer, &row);
                    let muted = self.muted_of(&computer, &row).is_some_and(|(_, muted)| muted);
                    let picked = self.picked(place.kind);
                    if mark.is_some() || muted || picked {
                        let put = match mark.map(|mark| mark.put) {
                            Some(Put::Done) => "done".to_owned(),
                            Some(Put::Snoozed(until)) => format!("snoozed-until-{}", until_words(until, crate::core::seconds()).replace(' ', "_")),
                            Some(Put::Archived) => "archived".to_owned(),
                            None => "-".to_owned(),
                        };
                        let _ = writeln!(out, "list-row {computer}.{} {rect} {put} {} {}", row.word(), if muted { "muted" } else { "-" }, if picked { "picked" } else { "-" });
                    }
                }
                Kind::Quick(_, _, _, quick) => {
                    let Some((computer, row)) = Bar::quick_row(place.kind).and_then(|kind| self.list.row_of(kind)) else { continue };
                    let _ = writeln!(out, "list-quick {computer}.{} {rect} {}", row.word(), if quick == Quick::Done { "done" } else { "snooze" });
                }
                _ => {}
            }
        }
        if !self.list.picked.is_empty() {
            // As every line: what, of which, where (nowhere of its own).
            let _ = writeln!(out, "list-picked {} 0 0 0 0 {}", self.list.picked.len(), self.list.picked.iter().map(|(computer, row)| format!("{computer}.{}", row.word())).collect::<Vec<_>>().join(" "));
        }
    }

    /// What a press does on a place of the list that is tidy's own.
    pub(super) fn tidy_tip(&self, kind: Kind) -> Option<String> {
        Some(match kind {
            Kind::Shelf(..) => {
                let (group, entry) = self.list.entry(kind)?;
                if self.shelf_open(&group.name, &entry.root) { "Fold the rows put away".into() } else { "Show the rows put away".into() }
            }
            Kind::Quick(_, _, _, quick) => {
                let (computer, row) = Bar::quick_row(kind).and_then(|kind| self.list.row_of(kind))?;
                let put = self.mark_of(&computer, &row).map(|mark| mark.put);
                match (quick, put) {
                    (Quick::Done, Some(Put::Done)) => "Mark as Not Done".into(),
                    (Quick::Done, _) => crate::app::shortcuts::hint("Mark as Done", crate::app::menus::Command::MarkDone),
                    (Quick::Snooze, Some(Put::Snoozed(_))) => "Bring back or snooze again".into(),
                    (Quick::Snooze, _) => crate::app::shortcuts::hint("Snooze", crate::app::menus::Command::Snooze),
                }
            }
            _ => return None,
        })
    }
}

/// What a row's own tile shows of where it is put, at the right of its
/// first line: Done's tick, or Snooze's clock.
pub(super) fn put_icon(put: Option<Put>) -> Option<Icon> {
    match put? {
        Put::Done => Some(Icon::Check),
        Put::Snoozed(_) => Some(Icon::Clock),
        Put::Archived => None,
    }
}

/// A workspace archived, as the page of them lists it.
pub struct Archived {
    pub computer: String,
    pub workspace: String,
    pub name: String,
    pub project: String,
    pub at: u64,
    pub deletable: bool,
    /// An agent in it asks now.
    pub asks: bool,
}

impl Bar {
    /// The row a menu of the list acts on for a workspace or an agent:
    /// none for a project's own folder, which is its heading; a task's
    /// agent goes with its task.
    pub fn row_for(&self, computer: &str, row: Row) -> Option<Row> {
        let group = self.list.groups.iter().find(|group| group.name == computer)?;
        match row {
            Row::Workspace(id) => group.rows.iter().find(|entry| entry.workspace == id && !entry.own && entry.start.is_none()).map(|_| Row::Workspace(id)),
            Row::Terminal(id) => {
                let entry = group.rows.iter().find(|entry| entry.start.is_none() && entry.agents.iter().any(|agent| agent.terminal == id))?;
                Some(if entry.own { Row::Terminal(id) } else { Row::Workspace(entry.workspace.clone()) })
            }
        }
    }

    /// What the computer in front told of its notifications: the revision
    /// of the list and how many are unread.
    pub fn notices(&self) -> (u64, u32) {
        self.sidebar.notices
    }

    /// How many the bell counts: the Sidebar's, of the kinds every client
    /// knows, and the others this window's list has unread.
    pub fn bell_count(&self) -> u32 {
        self.sidebar.notices.1.saturating_add(self.notices_more)
    }

    /// The filter's button, for its menu to go under.
    pub fn filter_button(&self) -> Rect {
        self.filter_rect()
    }

    /// The top of the bar at the window's bottom, or the window's bottom.
    pub fn above_foot(&self) -> i32 {
        if self.foot.on { self.foot.top() } else { self.size.1 as i32 }
    }

    /// Whether a workspace of the computer in front is muted, and with it each
    /// of its repositories.
    pub fn workspace_muted(&self, workspace: &str) -> bool {
        !workspace.is_empty() && self.sidebar.list.muted(&Row::Workspace(self.projects.row_id(workspace).to_owned()))
    }

    /// Whether a Terminal of the computer in front is muted: its
    /// workspace, or its tab as an agent of a project's own folder.
    pub fn terminal_muted(&self, id: u32) -> bool {
        self.workspace_id(id).is_some_and(|ws| self.sidebar.list.muted(&Row::Workspace(ws.to_owned()))) || self.sidebar.list.muted(&Row::Terminal(self.root(id)))
    }

    /// The kind of each agent that waits unseen, and whether it is muted:
    /// what the Dock may count.
    pub fn unseen_kinds(&self) -> impl Iterator<Item = (crate::notifications::Kind, bool)> + '_ {
        use crate::notifications::Kind;
        // A row the person put away is not waited for, unless it asks: a
        // question snoozed still counts.
        let put = |id: u32| match self.workspace_id(id) {
            Some(ws) if self.sidebar.list.mark(&Row::Workspace(ws.to_owned())).is_some() => true,
            _ => self.sidebar.list.mark(&Row::Terminal(self.root(id))).is_some(),
        };
        self.sidebar.unseen.iter().filter(move |&&id| self.looked != Some(id)).filter_map(move |&id| {
            let kind = match self.alert_sound(id) {
                Some(super::super::alerts::Sound::Blocked) => Kind::Asks,
                Some(super::super::alerts::Sound::Error) => Kind::Failed,
                Some(super::super::alerts::Sound::Limit) => Kind::Limit,
                _ => Kind::Done,
            };
            // One that waits for its plan to go on by itself is not waited for.
            let waits = kind == Kind::Limit && self.plan_stop(id).is_some_and(|stop| !stop.needs_you(crate::core::seconds()));
            (kind == Kind::Asks || !put(id) && !waits).then(|| (kind, self.terminal_muted(id)))
        })
    }

    /// The rows of this list's computer that are snoozed, each until when
    /// by this computer's clock.
    pub fn snoozed(&self) -> Vec<(Row, u64)> {
        self.sidebar
            .list
            .marks
            .iter()
            .filter_map(|(row, mark)| match mark.put {
                Put::Snoozed(until) => Some((row.clone(), until)),
                _ => None,
            })
            .collect()
    }

    /// The Terminals of a row of this list's computer whose agent asks:
    /// of a workspace, those in it; of an agent, those of its tab.
    pub fn asking(&self, row: &Row) -> Vec<u32> {
        let mut ids: Vec<u32> = self
            .facts
            .keys()
            .copied()
            .filter(|&id| match row {
                Row::Workspace(ws) => self.workspace_id(id) == Some(ws.as_str()),
                Row::Terminal(tab) => self.root(id) == *tab,
            })
            .filter(|&id| self.alert_sound(id) == Some(super::super::alerts::Sound::Blocked))
            .collect();
        ids.sort_unstable();
        ids
    }

    /// The archived workspaces of the computer in front, the last archived
    /// first.
    pub fn archived(&self) -> Vec<Archived> {
        let Some(group) = self.list.groups.iter().find(|group| group.name == self.list.active) else { return Vec::new() };
        let mut all: Vec<Archived> = group
            .rows
            .iter()
            .filter(|entry| !entry.own)
            .filter_map(|entry| {
                let mark = entry.put.filter(|mark| mark.put == Put::Archived)?;
                let deletable = self.projects.workspaces.iter().find(|ws| ws.id == entry.workspace).is_none_or(|ws| ws.deletable);
                let asks = entry.state == State::Waiting || entry.agents.iter().any(|agent| agent.state == State::Waiting) || entry.helpers.iter().any(|helper| helper.state == State::Waiting);
                Some(Archived { computer: group.name.clone(), workspace: entry.workspace.clone(), name: entry.name.clone(), project: entry.project.clone(), at: mark.at, deletable, asks })
            })
            .collect();
        all.sort_by_key(|one| std::cmp::Reverse(one.at));
        all
    }
}

/// The height the bar of the rows chosen takes at the list's foot, in
/// points.
pub(super) const CHOSEN: f64 = 48.;

/// What the bar's one named button does to all the rows chosen.
const DONE: &str = "Mark as Done";
const NOT_DONE: &str = "Mark as Not Done";
/// What a computer's list says where what it shows leaves none of its
/// projects, and the way back to all of them.
pub(super) const SHOW_ALL: &str = "Show All";

/// The texts the list has to know the width of, of what is tidy's own.
pub(super) const TEXTS: [(Style, &str); 4] = [(Style::Message, Filter::NeedsYou.nothing()), (Style::Message, Filter::Working.nothing()), (Style::Message, Filter::MineToday.nothing()), (Style::Tab, SHOW_ALL)];

impl Filter {
    /// What a computer's list says where this leaves none of its projects.
    pub(super) const fn nothing(self) -> &'static str {
        match self {
            Filter::All => "",
            Filter::NeedsYou => "Nothing matches Needs You.",
            Filter::Working => "Nothing matches Working.",
            Filter::MineToday => "Nothing matches Mine Today.",
        }
    }
}

impl Bar {
    /// While rows are chosen, a bar at the list's foot says how many and
    /// does to them all what a row's menu does: Mark as Done by its name,
    /// Snooze and Archive in its "…", and × lets go of them. Its card
    /// first, then its buttons over it from the right.
    pub(super) fn chosen_bar(&self) -> Vec<(Rect, Action)> {
        let picked = &self.list.picked;
        if picked.is_empty() || !self.listed() {
            return Vec::new();
        }
        let side = self.side();
        let card = Rect { x: self.px(10.), y: self.list_bottom() + self.px(4.), width: side - self.px(20.), height: self.px(CHOSEN - 8.) };
        let square = self.px(30.);
        let at = |x: i32, width: i32, height: i32| Rect { x, y: card.y + (card.height - height) / 2, width, height };
        let let_go = at(card.x + card.width - self.px(5.) - square, square, square);
        let more = at(let_go.x - self.px(2.) - square, square, square);
        let rows = picked.clone();
        let done = self.chosen_done();
        let wide = self.chosen_button_wide(if done { NOT_DONE } else { DONE });
        let button = at(more.x - self.px(4.) - wide, wide, self.px(24.));
        vec![
            // The card is pressed for nothing: it only keeps a press off the
            // rows under it.
            (card, Action::BlocksPresses),
            (let_go, Action::LetGo),
            (more, Action::ChosenMenu),
            (button, Action::Put { rows, how: if done { How::Back } else { How::Done } }),
        ]
    }

    /// Whether every row chosen is Done: the bar's button brings them
    /// back.
    fn chosen_done(&self) -> bool {
        self.list.picked.iter().all(|(computer, row)| self.mark_of(computer, row).is_some_and(|mark| mark.put == Put::Done))
    }

    /// How wide the bar's button is with its words.
    fn chosen_button_wide(&self, words: &str) -> i32 {
        (Style::Quiet.wide(words) * self.scale).ceil() as i32 + self.px(18.)
    }

    /// Where the menu of the bar's "…" opens from: the "…" across, the
    /// whole bar high, so that it stands over the bar from the "…"'s left
    /// edge and covers none of it.
    pub fn chosen_more(&self) -> Option<Rect> {
        let bar = self.chosen_bar();
        let at = |which: Action| bar.iter().find(|(_, action)| *action == which).map(|&(r, _)| r);
        let (card, more) = (at(Action::BlocksPresses)?, at(Action::ChosenMenu)?);
        Some(Rect { x: more.x, width: more.width, ..card })
    }

    /// Draws a piece of the bar of the rows chosen: whether it was one.
    pub(super) fn chosen_marks(&self, r: Rect, action: &Action, over: bool, theme: &Theme, p: &mut Paint<'_, '_>) -> bool {
        let c = &theme.chrome;
        // The "…" opens its menu from the whole bar's height.
        let over = (*action == Action::ChosenMenu && self.chosen_more().is_some_and(crate::app::look::opened)) || over;
        let state = crate::app::look::State::hover(over);
        match action {
            Action::BlocksPresses => {
                p.fill(r, 10., tint(theme.accent(), 0x26));
                // The count's words give way to the buttons: "3 chosen", or
                // the number alone, or nothing.
                let button = self.chosen_bar().into_iter().find_map(|(b, action)| matches!(action, Action::Put { .. }).then_some(b));
                let x = r.x + self.px(14.);
                let room = button.map_or(r.x + r.width, |b| b.x) - self.px(8.) - x;
                let count = self.list.picked.len();
                let words = [format!("{count} chosen"), count.to_string()].into_iter().find(|words| (Style::Title.wide(words) * self.scale).ceil() as i32 <= room);
                if let Some(words) = words {
                    p.text(Rect { x, width: room, ..r }, &words, Style::Title, Align::Start, c.label);
                }
            }
            Action::LetGo => crate::app::look::cross(p, r, over, theme),
            Action::ChosenMenu => {
                crate::app::look::button(p, r, "", None, crate::app::look::Kind::Quiet, state, theme);
                p.sized(r, Icon::More, 16., if over { c.label } else { c.secondary });
            }
            Action::Put { how: How::Done | How::Back, .. } => {
                let words = if matches!(action, Action::Put { how: How::Back, .. }) { NOT_DONE } else { DONE };
                crate::app::look::button(p, r, words, None, crate::app::look::Kind::Plain, state, theme);
            }
            _ => return false,
        }
        true
    }

    /// What a piece of the bar of the rows chosen is called in the
    /// window's tests, and what it says there.
    pub(super) fn chosen_words(&self, action: &Action) -> Option<(&'static str, String)> {
        Some(match action {
            Action::BlocksPresses => ("list-chosen", self.list.picked.len().to_string()),
            Action::LetGo => ("list-chosen-let-go", String::new()),
            Action::ChosenMenu => ("list-chosen-more", String::new()),
            Action::Put { how: How::Done, .. } => ("list-chosen-done", DONE.to_owned()),
            Action::Put { how: How::Back, .. } => ("list-chosen-back", NOT_DONE.to_owned()),
            _ => return None,
        })
    }

    /// What the pointer resting on a piece of the bar says: the key where
    /// a button says its name, what a button with no name does.
    pub(super) fn chosen_tip(action: &Action) -> Option<String> {
        use crate::app::{menus::Command, shortcuts::hint};
        Some(match action {
            Action::LetGo => "Let go (Esc)".to_owned(),
            Action::ChosenMenu => "More".to_owned(),
            Action::Put { how: How::Done, .. } => hint(DONE, Command::MarkDone),
            Action::Put { how: How::Back, .. } => hint(NOT_DONE, Command::MarkDone),
            _ => return None,
        })
    }
}

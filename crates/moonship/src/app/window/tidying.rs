//! The window's side of a tidy list and of the notifications: what a
//! press, a menu or a key does to rows, the toast that says it with Undo
//! (the window's own, at the bottom right),
//! the rows chosen with ⌘ and Shift, the bell's list and the page of
//! archived workspaces, and what rings.
use super::menu::{Menu, Offer};
use super::*;
use crate::app::icons::Icon;
use crate::app::projects::ProjectGroup;
use crate::app::sidebar::{Action, Filter, How, Seeing};
use crate::app::tidy::{self, Floating, Line, Notices, Outcome, Until, UntilOutcome};
use crate::notifications::{Kind, Read, Ways};
use crate::rows::{Put, Row};

/// What a computer's list knows of the workspace that news are of.
fn known<'a>(bar: Option<&'a Bar>, n: &'a Read) -> tidy::Of<'a> {
    bar.map_or_else(|| tidy::Of::unknown(n), |bar| bar.news_of(n))
}

/// The title and the words of the system's own notification, which has no
/// room of its own for the place: a program's says where it came from before
/// its words, news of a pull request where that is after them.
fn shown(notice: &Read, of: &tidy::Of<'_>) -> (String, String) {
    use crate::notifications::{TITLE, clip, from_program};
    if from_program(&notice.about) {
        return (clip(&format!("{}: {}", notice.about, notice.title), TITLE), notice.body.clone());
    }
    let tidy::Said { title, place, line } = tidy::said(notice, of);
    if title == notice.title {
        return (title, notice.body.clone());
    }
    let title = if place.is_empty() { title } else { format!("{title} · {place}") };
    (clip(&title, TITLE), line)
}

#[derive(Default)]
pub(super) struct Tidying {
    /// What each toast's Undo does, by the command it gives: the newest
    /// last, as many as there are toasts at most.
    undos: Vec<(isize, Back)>,
    told: isize,
    /// Asks on their way, and what they were about.
    sending: Vec<mpsc::Receiver<Result<(), String>>>,
    /// The notices of the computer in front, which the bell lists.
    notices: Notices,
    /// Those of the other computers that a window is open for: news there
    /// rings as well.
    elsewhere: Vec<Notices>,
    /// The system's notifications a Terminal's number does not say enough
    /// of: the number a press on one comes back with, the computer it is
    /// of and what it tells, the newest last.
    shown: std::collections::VecDeque<(u32, String, Read)>,
    /// The news of plans that rang lately.
    rang: Vec<Rang>,
    bell: Option<Floating>,
    archived: Option<Floating>,
    until: Option<Until>,
}

impl Tidying {
    /// Whether one of its two cards stands over the dimmed window: the
    /// archived workspaces, or the time a row is snoozed until.
    pub(super) fn sheet(&self) -> bool {
        self.archived.is_some() || self.until.is_some()
    }

    /// A computer is in front from now on: what was followed of it for
    /// another window goes on, and so does that of the one before.
    fn comes_in_front(&mut self, computer: &str) {
        if self.notices.computer != computer {
            let at = self.elsewhere.iter().position(|of| of.computer == computer);
            let next = at.map_or_else(|| Notices::of(computer), |at| self.elsewhere.remove(at));
            self.elsewhere.push(std::mem::replace(&mut self.notices, next));
        }
    }

    fn notices_of(&mut self, computer: &str) -> &mut Notices {
        if self.notices.computer == computer {
            return &mut self.notices;
        }
        let at = self.elsewhere.iter().position(|of| of.computer == computer).unwrap_or(self.elsewhere.len());
        if at == self.elsewhere.len() {
            self.elsewhere.push(Notices::of(computer));
        }
        &mut self.elsewhere[at]
    }

    /// Whether the time a row is snoozed until is being written.
    pub(super) fn asks_until(&self) -> bool {
        self.until.is_some()
    }

    /// What the system's notification of a number tells, with its computer:
    /// none where the number is a Terminal's.
    pub(super) fn told_as(&self, number: u32) -> Option<(&str, &Read)> {
        self.shown.iter().find(|(known, ..)| *known == number).map(|(_, computer, notice)| (computer.as_str(), notice))
    }
}

/// News of a plan that rang: the computer that told them, whose account the
/// plan is of, where that is known, and the system's notification of them,
/// where there was one.
struct Rang {
    kind: Kind,
    computer: String,
    title: String,
    account: Option<(agents::Agent, String)>,
    at: Instant,
    shown: Option<String>,
}

/// How long the news of a plan are the same from another computer: each
/// reads its accounts every ten minutes, by a clock of its own.
const ONE_PLAN: Duration = Duration::from_secs(30 * 60);

impl Rang {
    /// Whether `new` are the same news from another computer: of the same
    /// account, by whatever name each has it, and where that is not known
    /// of both, in the same words.
    fn again(&self, new: &Rang) -> bool {
        let same = match (&self.account, &new.account) {
            (Some((agent, one)), Some((other_agent, other))) => agent == other_agent && one.eq_ignore_ascii_case(other),
            _ => self.title == new.title,
        };
        self.kind == new.kind && self.computer != new.computer && same && self.at.elapsed() < ONE_PLAN
    }
}

/// What is asked of each computer to put rows back.
type Asks = Vec<(Connection, Vec<String>)>;

/// The way back from what was done to the list of a computer.
pub(super) enum Back {
    Rows(Asks),
    /// The group that was taken apart there is made again.
    Group(String, ProjectGroup),
    /// The project with this folder that was archived there is shown again.
    Project(String, String),
    /// A repository that was put into a project there leaves it, or one that
    /// was taken out goes in again.
    Repository(String, super::repositories::What),
}

/// The first command a toast's Undo of rows gives: one a toast.
const UNDO_ROWS: isize = 1 << 21;

/// How many seconds a snooze's choice is from now, by this computer's
/// clock: `In 1 Hour`, `This Evening` (18:00), `Tomorrow` (09:00) and `Next
/// Week` (Monday 09:00), as T3 Code offers them.
fn snoozes(now: u64) -> Vec<(String, u64)> {
    let midnight = crate::app::sidebar::tidy::midnight(now);
    let at = |days: u64, hour: u64| midnight + days * 86_400 + hour * 3600;
    let weekday = ((now as i64 + crate::app::new_tab::offset()).div_euclid(86_400) + 4).rem_euclid(7) as u64;
    let mut all = vec![("In 1 Hour".to_owned(), now + 3600), ("In 3 Hours".to_owned(), now + 3 * 3600)];
    if at(0, 18) > now + 3600 {
        all.push(("This Evening".to_owned(), at(0, 18)));
    }
    all.push(("Tomorrow".to_owned(), at(1, 9)));
    let monday = (8 - weekday) % 7;
    all.push(("Next Week".to_owned(), at(if monday == 0 { 7 } else { monday }, 9)));
    all.into_iter().map(|(words, until)| (words, until.saturating_sub(now))).collect()
}

/// The most of the system's notifications one answer posts: a burst
/// shows its newest.
const BURST: usize = 3;

/// How many of the system's notifications are known by what they tell.
const SHOWN: usize = 64;

/// Whether a notification's link is a page on the web, the one kind a
/// press opens.
fn web_link(link: &str) -> bool {
    let scheme = link.split_once("://").map(|(scheme, _)| scheme.to_ascii_lowercase());
    matches!(scheme.as_deref(), Some("http" | "https")) && !link.contains(char::is_whitespace)
}

/// Why Archive leaves an agent in a project's own folder where it is: its
/// row is no workspace's.
const NOT_ARCHIVED: &str = "Only a workspace on a branch can be archived.";

/// What is said of the rows that stayed because their agent asks: why, for
/// one pressed alone; how many, of several.
fn stayed_words(stayed: usize, of: usize) -> String {
    match (stayed, of) {
        (1, 1) => crate::rows::ASKS.to_owned(),
        (1, _) => "1 stayed because it asks you.".to_owned(),
        (n, all) if n == all => format!("All {n} ask you. Answer them, or snooze them."),
        (n, _) => format!("{n} stayed because they ask you."),
    }
}

/// An item of a menu for `rows`: one row's shows its key, that of several
/// says how many they are, as in "Archive 2 Rows".
fn rows_item(menu: &mut Menu, rows: &[(String, Row)], (does, rest, how): (&str, &str, How), key: Option<Command>) {
    let offer = Offer::List(Action::Put { rows: rows.to_vec(), how });
    let space = if rest.is_empty() || rest == "…" { "" } else { " " };
    match key {
        Some(key) if rows.len() == 1 => menu.keyed(format!("{does}{space}{rest}"), offer, key),
        None if rows.len() == 1 => menu.add(format!("{does}{space}{rest}"), offer),
        _ => menu.add(format!("{does} {} Rows{space}{rest}", rows.len()), offer),
    }
}

impl Viewer {
    /// The connection to a computer by its name in the list.
    pub(super) fn route_of(&self, computer: &str) -> Option<Connection> {
        if computer == self.connection.name() {
            return Some(self.connection.clone());
        }
        self.fleet.routes().into_iter().find(|route| route.name() == computer)
    }

    /// The rows a menu or a key acts on: those chosen with ⌘ or Shift where
    /// `row` is one of them, or `row` alone.
    pub(super) fn rows_for(&self, row: Option<(String, Row)>) -> Vec<(String, Row)> {
        let Some(bar) = &self.bar else { return Vec::new() };
        let picks = bar.picks();
        match row {
            Some(row) if picks.contains(&row) => picks.to_vec(),
            Some(row) => vec![row],
            None if !picks.is_empty() => picks.to_vec(),
            None => bar.row_in_front().into_iter().collect(),
        }
    }

    /// Does what a press of tidy's own asks; any other comes back.
    pub(super) fn tidy_action(&mut self, view: View, action: Action) -> Option<Action> {
        match action {
            Action::Done { computer, row } => {
                let rows = self.rows_for(Some((computer, row)));
                let how = if self.all_put(&rows, |put| put == Put::Done) { How::Back } else { How::Done };
                self.put_rows(view, rows, how);
            }
            Action::Snooze { computer, row } => {
                let under = self.bar.as_ref().and_then(|bar| bar.snooze_button(&computer, &row));
                let rows = self.rows_for(Some((computer, row)));
                self.snooze_menu(view, rows, under);
            }
            Action::Shelf { computer, project } => {
                if let Some(bar) = &mut self.bar {
                    bar.shelf(&computer, &project);
                }
            }
            // An archived project's rows, shown or left out (0.31).
            Action::Archived { computer } => {
                if let Some(bar) = &mut self.bar {
                    bar.show_archived(&computer);
                }
            }
            Action::Filter => self.filter_menu(view),
            Action::See(seeing) => {
                if let Some(bar) = &mut self.bar {
                    bar.see(seeing);
                }
            }
            Action::Bell => self.toggle_bell(view),
            Action::BlocksPresses => {}
            Action::ChosenMenu => self.chosen_menu(view),
            Action::LetGo => {
                if let Some(bar) = &mut self.bar {
                    bar.let_go();
                }
            }
            ref named if let Some(page) = crate::app::sidebar::named::Page::of(named) => {
                self.handle(view, Event::Command(page.command() as isize));
            }
            Action::Put { rows, how } => self.put_rows(view, rows, how),
            Action::Read { computer, number, read } => {
                let words = match number {
                    Some(number) => vec![if read { "read" } else { "unread" }.to_owned(), number.to_string()],
                    None => ["read".to_owned(), "all".to_owned()].into_iter().chain(crate::notifications::kinds_words()).collect(),
                };
                if let Some(route) = self.route_of(&computer) {
                    self.tidying.sending.push(tidy::send(vec![(route, words)], view.waker()));
                }
            }
            other => return Some(other),
        }
        view.request_frame();
        None
    }

    fn all_put(&self, rows: &[(String, Row)], is: impl Fn(Put) -> bool) -> bool {
        let Some(bar) = &self.bar else { return false };
        !rows.is_empty() && rows.iter().all(|(computer, row)| bar.mark_of(computer, row).is_some_and(|mark| is(mark.put)))
    }

    /// A key or a command of the menu bar, on the row in front or the rows
    /// chosen.
    pub(super) fn tidy_command(&mut self, view: View, command: Command) {
        let rows = self.rows_for(None);
        match command {
            Command::MarkDone if !rows.is_empty() => {
                let how = if self.all_put(&rows, |put| put == Put::Done) { How::Back } else { How::Done };
                self.put_rows(view, rows, how);
            }
            // The key's menu stands at the row it is for, where that is in
            // sight.
            Command::Snooze if !rows.is_empty() => {
                let under = rows.first().and_then(|(computer, row)| self.bar.as_ref()?.snooze_button(computer, row));
                self.snooze_menu(view, rows, under);
            }
            Command::Archive if !rows.is_empty() => {
                let how = if self.all_put(&rows, |put| put == Put::Archived) { How::Back } else { How::Archive };
                self.put_rows(view, rows, how);
            }
            Command::MuteWorkspace if !rows.is_empty() => {
                let muted = self.all_muted(&rows);
                self.put_rows(view, rows, How::Mute(!muted));
            }
            Command::Notifications => self.toggle_bell(view),
            Command::ArchivedWorkspaces => self.open_archived(view),
            Command::NotificationSettings => self.open_rings(view),
            _ => self.toast_failed(view, "Choose a workspace or an agent in the list first."),
        }
        view.request_frame();
    }

    /// Puts rows where the person chose, says so with Undo, and lets go of
    /// the rows chosen.
    fn put_rows(&mut self, view: View, rows: Vec<(String, Row)>, how: How) {
        match how {
            How::SnoozeMenu => return self.snooze_menu(view, rows, None),
            How::SnoozeUntil => {
                self.tidying.bell = None;
                self.tidying.archived = None;
                self.tidying.until = Some(Until::new(rows));
                view.request_frame();
                return;
            }
            _ => {}
        }
        let Some(bar) = &self.bar else { return };
        let now = crate::core::seconds();
        let mut asks = Vec::new();
        let mut undo = Vec::new();
        let mut named = Vec::new();
        // Rows whose agent asks are not put out of sight: they stay. An
        // agent in a project's own folder is no workspace to archive.
        let (mut stayed, mut unfit) = (0, false);
        for (computer, row) in &rows {
            let Some(route) = self.route_of(computer) else { continue };
            if matches!(how, How::Done | How::Archive) && bar.asks(computer, row) {
                stayed += 1;
                continue;
            }
            let word = row.word();
            let before = bar.mark_of(computer, row);
            let (words, back): (Vec<String>, Vec<String>) = match how {
                How::Mute(on) => {
                    let Some((muted_row, muted)) = bar.muted_of(computer, row) else { continue };
                    if muted == on {
                        continue;
                    }
                    let word = muted_row.word();
                    (vec!["mute".into(), word.clone(), if on { "on" } else { "off" }.into()], vec!["mute".into(), word, if on { "off" } else { "on" }.into()])
                }
                How::Archive if !matches!(row, Row::Workspace(_)) => {
                    unfit = true;
                    continue;
                }
                _ => {
                    let to = match how {
                        How::Done => vec!["done".into(), word.clone(), "person".into()],
                        How::Back => vec!["restore".into(), word.clone()],
                        How::Snooze(after) => vec!["snooze".into(), word.clone(), format!("+{after}")],
                        How::Archive => vec!["archive".into(), word.clone()],
                        How::Mute(_) | How::SnoozeMenu | How::SnoozeUntil => continue,
                    };
                    let back = match before.map(|mark| mark.put) {
                        None => vec!["restore".into(), word.clone()],
                        Some(Put::Done) => vec!["done".into(), word.clone(), "person".into()],
                        Some(Put::Snoozed(until)) if until > now + 60 => vec!["snooze".into(), word.clone(), format!("+{}", until - now)],
                        Some(Put::Snoozed(_)) => vec!["restore".into(), word.clone()],
                        Some(Put::Archived) => vec!["archive".into(), word.clone()],
                    };
                    (to, back)
                }
            };
            named.push(bar.row_words(computer, row));
            asks.push((route.clone(), words));
            undo.push((route, back));
        }
        if asks.is_empty() {
            if stayed > 0 {
                self.toast_failed(view, stayed_words(stayed, rows.len()));
            } else if unfit {
                self.toast_failed(view, NOT_ARCHIVED);
            }
            return;
        }
        let who = match named.as_slice() {
            [one] if !one.is_empty() => one.clone(),
            [_] => "1 row".to_owned(),
            all => format!("{} rows", all.len()),
        };
        let words = match how {
            How::Done => format!("Marked {who} as Done"),
            How::Back => format!("Brought {who} back to the list"),
            How::Snooze(after) => format!("Snoozed {who} until {}", crate::app::sidebar::tidy::until_words(now + after, now)),
            How::Archive => format!("Archived {who}. Nothing was deleted."),
            How::Mute(true) => format!("Muted {who}"),
            How::Mute(false) => format!("Unmuted {who}"),
            How::SnoozeMenu | How::SnoozeUntil => String::new(),
        };
        let stayed = (stayed > 0).then(|| stayed_words(stayed, rows.len()));
        let words = stayed.into_iter().chain(unfit.then(|| NOT_ARCHIVED.to_owned())).fold(words, |words, more| format!("{}. {more}", words.trim_end_matches('.')));
        self.tidying.sending.push(tidy::send(asks, view.waker()));
        if let Some(bar) = &mut self.bar {
            bar.let_go();
        }
        if undo.is_empty() {
            self.toast(view, None, words, None);
        } else {
            self.tell_done(view, words, Back::Rows(undo));
        }
    }

    /// Says what was done to the list, with Undo for what undoes it.
    pub(super) fn tell_done(&mut self, view: View, words: String, undo: Back) {
        self.tidying.told = (self.tidying.told + 1) % 1000;
        let command = UNDO_ROWS + self.tidying.told;
        self.tidying.undos.push((command, undo));
        if self.tidying.undos.len() > 3 {
            self.tidying.undos.remove(0);
        }
        self.toast(view, None, words, Some(("Undo", command)));
    }

    /// What offered to undo something goes, as it was overtaken since.
    pub(super) fn withdraw_back(&mut self, overtaken: impl Fn(&Back) -> bool) {
        let gone: Vec<isize> = self.tidying.undos.iter().filter(|(_, back)| overtaken(back)).map(|(command, _)| *command).collect();
        self.tidying.undos.retain(|(command, _)| !gone.contains(command));
        gone.into_iter().for_each(|command| self.withdraw(command));
    }

    /// The times a row is snoozed until, as a menu: under the row's own
    /// button where it was pressed.
    fn snooze_menu(&mut self, view: View, rows: Vec<(String, Row)>, under: Option<Rect>) {
        if rows.is_empty() {
            return;
        }
        let mut menu = Menu::new();
        let now = crate::core::seconds();
        if self.all_put(&rows, |put| matches!(put, Put::Snoozed(_))) {
            menu.add("Bring Back Now", Offer::List(Action::Put { rows: rows.clone(), how: How::Back }));
            menu.rule();
        }
        for (words, after) in snoozes(now) {
            let until = crate::app::sidebar::tidy::until_words(now + after, now);
            let until = until.strip_prefix("Tomorrow ").unwrap_or(&until);
            menu.add(format!("{words} · {until}"), Offer::List(Action::Put { rows: rows.clone(), how: How::Snooze(after) }));
        }
        menu.rule();
        menu.add("Until a Time…", Offer::List(Action::Put { rows, how: How::SnoozeUntil }));
        self.offer_at(view, menu, under);
    }

    /// The menu of the "…" of the bar of the rows chosen: what else is done
    /// to them all, as a row's menu does it. Over the bar, which stands at
    /// the list's foot.
    fn chosen_menu(&mut self, view: View) {
        let Some(bar) = &self.bar else { return };
        let (rows, more) = (bar.picks().to_vec(), bar.chosen_more());
        if rows.is_empty() {
            return;
        }
        let mut menu = Menu::new();
        self.rows_items(&mut menu, &rows, true);
        self.offer_at(view, menu, more);
        if let Some(more) = more {
            self.menu_over(more);
        }
    }

    /// What the list shows: a filter of four, and two switches.
    fn filter_menu(&mut self, view: View) {
        let Some(bar) = &self.bar else { return };
        let seeing = bar.seeing();
        let mut menu = Menu::new();
        for filter in Filter::ALL {
            menu.choose(filter.title(), seeing.filter == filter, Offer::List(Action::See(Seeing { filter, ..seeing })));
        }
        menu.rule();
        menu.choose("Hide Done", seeing.hide_done, Offer::List(Action::See(Seeing { hide_done: !seeing.hide_done, ..seeing })));
        menu.choose("Hide Workspaces Without Agents", seeing.hide_empty, Offer::List(Action::See(Seeing { hide_empty: !seeing.hide_empty, ..seeing })));
        menu.rule();
        menu.add("Archived Workspaces…", Offer::Command(Command::ArchivedWorkspaces));
        let under = self.bar.as_ref().map(|bar| bar.filter_button());
        self.offer_at(view, menu, under);
    }

    /// The items a row's menu gains: what holds of the row, `first` (as
    /// Pin to Top), then Done, Snooze, Mute, Put to Sleep and Archive; for
    /// all the rows chosen where it is one of them. An agent's own row says
    /// further down whether that one sleeps, but for several rows: whether
    /// they are several is told.
    pub(super) fn tidy_items(&self, menu: &mut Menu, computer: &str, row: Row, first: Option<(&'static str, Offer)>) -> bool {
        let Some(bar) = &self.bar else { return false };
        menu.rule();
        let agent = matches!(row, Row::Terminal(_));
        let heading = (!agent).then(|| row.clone());
        let Some(row) = bar.row_for(computer, row) else {
            if let Some((title, offer)) = first {
                menu.add(title, offer);
            }
            // The heading of a project on another computer.
            if let Some(heading) = heading {
                self.sleep_item(menu, &self.row_agents(computer, &heading), 1);
            }
            return false;
        };
        let rows = self.rows_for(Some((computer.to_owned(), row.clone())));
        let one = rows.len() == 1;
        // One row put away says why, and until when.
        if one && let Some(mark) = bar.mark_of(computer, &row) {
            use crate::rows::Why;
            let words = match (mark.put, mark.why) {
                (Put::Done, Why::Merged) => "Done when its pull request was merged".to_owned(),
                (Put::Done, Why::Untouched) => "Done after it rested untouched".to_owned(),
                (Put::Done, Why::Task) => "Done when its scheduled task ended".to_owned(),
                (Put::Snoozed(until), _) => format!("Snoozed until {}", crate::app::sidebar::tidy::until_words(until, crate::core::seconds())),
                _ => String::new(),
            };
            if !words.is_empty() {
                menu.heading(words);
            }
        }
        if let Some((title, offer)) = first {
            menu.add(title, offer);
        }
        let done = if self.all_put(&rows, |put| put == Put::Done) { ("Mark", "as Not Done", How::Back) } else { ("Mark", "as Done", How::Done) };
        rows_item(menu, &rows, done, Some(Command::MarkDone));
        self.rows_items(menu, &rows, !agent || !one);
        !one
    }

    /// What is done with `rows` besides Done, in a row's menu and in that of
    /// the bar of the rows chosen: the same items in the same words. Whether
    /// an agent sleeps its own row says further down (`sleeps`).
    fn rows_items(&self, menu: &mut Menu, rows: &[(String, Row)], sleeps: bool) {
        if self.all_put(rows, |put| matches!(put, Put::Snoozed(_))) {
            rows_item(menu, rows, ("Bring", "Back Now", How::Back), None);
        }
        rows_item(menu, rows, ("Snooze", "…", How::SnoozeMenu), Some(Command::Snooze));
        if rows.iter().any(|(computer, row)| self.bar.as_ref().is_some_and(|bar| bar.muted_of(computer, row).is_some())) {
            let muted = self.all_muted(rows);
            menu.add(if muted { "Unmute Notifications" } else { "Mute Notifications" }, Offer::List(Action::Put { rows: rows.to_vec(), how: How::Mute(!muted) }));
        }
        if sleeps {
            self.sleep_item(menu, &self.agents_in(rows), rows.len());
        }
        if rows.iter().all(|(_, row)| matches!(row, Row::Workspace(_))) {
            if self.all_put(rows, |put| put == Put::Archived) {
                rows_item(menu, rows, ("Restore", "", How::Back), None);
            } else {
                rows_item(menu, rows, ("Archive", "", How::Archive), Some(Command::Archive));
            }
        }
    }

    /// Whether the notifications of all of them are muted.
    fn all_muted(&self, rows: &[(String, Row)]) -> bool {
        rows.iter().all(|(computer, row)| self.bar.as_ref().and_then(|bar| bar.muted_of(computer, row)).is_some_and(|(_, muted)| muted))
    }

    fn toggle_bell(&mut self, view: View) {
        if self.tidying.bell.take().is_some() {
            view.request_frame();
            return;
        }
        self.tidying.archived = None;
        let anchor = self.bar.as_ref().and_then(|bar| bar.bell_button());
        let mut bell = Floating::new(anchor, "Notifications", ("No notifications yet", "What an agent finishes, asks or fails at is listed here, newest first."));
        bell.head = (self.tidying.notices.unread > 0).then_some("Mark All Read");
        bell.gear = true;
        self.tidying.bell = Some(bell);
        self.tidying.notices.again();
        view.request_frame();
    }

    /// Whether the bell's list is open.
    pub(super) fn bell_open(&self) -> bool {
        self.tidying.bell.is_some()
    }

    pub(super) fn close_bell(&mut self, view: View) {
        self.tidying.bell = None;
        view.request_frame();
    }

    /// What rings: Settings, at its Notifications.
    pub(super) fn open_rings(&mut self, view: View) {
        self.tidying.bell = None;
        self.tidying.archived = None;
        self.tidying.until = None;
        self.settings_section(view, "notifications");
        view.request_frame();
    }

    fn open_archived(&mut self, view: View) {
        self.tidying.bell = None;
        self.tidying.archived = Some(Floating::new(None, "Archived Workspaces", ("No archived workspaces", "A workspace you archive leaves the list and waits here. Nothing of it is deleted.")));
        view.request_frame();
    }

    /// The archived workspaces of the computer in front, as the page lists
    /// them.
    fn archived_lines(&self) -> (Vec<(String, String)>, Vec<Line>) {
        let Some(bar) = &self.bar else { return (Vec::new(), Vec::new()) };
        let now = crate::core::seconds();
        let rows = bar.archived();
        let lines = rows
            .iter()
            .map(|one| Line {
                // One whose agent asks shows its question, as the list would.
                icon: if one.asks { Icon::Question } else { Icon::Archive },
                ink: one.asks.then(|| self.theme.chrome.status[2]),
                title: one.name.clone(),
                end: crate::notifications::age(now, one.at),
                under: one.project.clone(),
                unread: false,
                buttons: vec!["Restore", if one.deletable { "Delete…" } else { "Remove…" }],
            })
            .collect();
        (rows.into_iter().map(|one| (one.computer, one.workspace)).collect(), lines)
    }

    fn computer_title(&self) -> String {
        let name = self.connection.name();
        match name {
            "local" if cfg!(target_os = "macos") => "This Mac".into(),
            "local" => "This computer".into(),
            name => name.to_owned(),
        }
    }

    /// A command while one of tidy's cards is open. Close is of the card
    /// alone, never of the tab behind it, and Select All of what is typed in
    /// one over the dimmed window; any other puts the card away, as every
    /// card, and is done. Whether it was the card's.
    fn tidy_card_takes(&mut self, view: View, command: Command) -> bool {
        let sheet = self.tidying.sheet();
        if !sheet && self.tidying.bell.is_none() {
            return false;
        }
        match command {
            Command::SelectAll | Command::ClearScrollback if sheet => {
                if let Some(card) = self.tidying.until.as_mut().filter(|_| command == Command::SelectAll) {
                    card.field.select_all();
                }
            }
            // The bell's own key puts it away itself.
            Command::Notifications if !sheet => return false,
            Command::Bigger | Command::Smaller | Command::ActualSize => return false,
            _ => {
                (self.tidying.until, self.tidying.archived, self.tidying.bell) = (None, None, None);
                self.forget_pointer(view);
            }
        }
        view.request_frame();
        command == Command::CloseTerminal || sheet && matches!(command, Command::SelectAll | Command::ClearScrollback)
    }

    /// Events for what tidy shows over the window, and the presses with ⌘
    /// or Shift that choose rows.
    pub(super) fn tidy_input(&mut self, view: View, event: &Event) -> bool {
        let (size, scale) = (self.size, self.glyphs.scale);
        let above = self.bar.as_ref().map_or(size.1 as i32, |bar| bar.above_foot());
        if let Event::Command(number) = event
            && let Some(command) = Command::numbered(*number)
            && self.tidy_card_takes(view, command)
        {
            return true;
        }
        // The card that asks until when holds every key and press.
        if let Some(card) = &mut self.tidying.until {
            if matches!(event, Event::Copy) {
                if let Some(words) = card.field.selected_text() {
                    let _ = view.set_pasteboard_text(words);
                }
                if std::mem::take(&mut self.copy_wanted) {
                    reply_text(&view.private_pasteboard_text().unwrap_or_default());
                }
                return true;
            }
            if !matches!(event, Event::Key(_) | Event::Text(_) | Event::Paste(_) | Event::Marked { .. } | Event::Mouse(_) | Event::Scroll(_)) {
                return false;
            }
            match card.input(event, size, scale, view) {
                UntilOutcome::Stay => {}
                UntilOutcome::Close => {
                    self.tidying.until = None;
                    view.request_frame();
                }
                UntilOutcome::Snooze(at) => {
                    let Some(card) = self.tidying.until.take() else { return true };
                    let after = at.saturating_sub(crate::core::seconds()).max(60);
                    self.put_rows(view, card.rows, How::Snooze(after));
                }
            }
            return true;
        }
        if let Some(bell) = &mut self.tidying.bell {
            let lines = tidy::bell_lines(&self.tidying.notices.list, |n| known(self.bar.as_ref(), n), &self.theme);
            match bell.input(event, &lines, size, scale, above, view) {
                Outcome::Stay => return matches!(event, Event::Mouse(_) | Event::Scroll(_)),
                Outcome::Through => {}
                Outcome::Close => {
                    self.tidying.bell = None;
                    view.request_frame();
                    return true;
                }
                Outcome::Head => {
                    let computer = self.connection.name().to_owned();
                    self.tidy_action(view, Action::Read { computer, number: None, read: true });
                    return true;
                }
                Outcome::Gear => {
                    self.open_rings(view);
                    return true;
                }
                Outcome::Row(at) | Outcome::First(at) | Outcome::Other(at) => {
                    let Some(notice) = self.tidying.notices.list.get(at).cloned() else { return true };
                    self.tidying.bell = None;
                    self.press_notice(view, notice);
                    view.request_frame();
                    return true;
                }
                Outcome::Menu(at) => {
                    let Some(notice) = self.tidying.notices.list.get(at) else { return true };
                    let computer = self.connection.name().to_owned();
                    let mut menu = Menu::new();
                    menu.add(if notice.read { "Mark as Unread" } else { "Mark as Read" }, Offer::List(Action::Read { computer: computer.clone(), number: Some(notice.number), read: !notice.read }));
                    if self.tidying.notices.unread > 0 {
                        menu.add("Mark All Read", Offer::List(Action::Read { computer, number: None, read: true }));
                    }
                    self.offer_at(view, menu, None);
                    return true;
                }
            }
        }
        if self.tidying.archived.is_some() {
            let (rows, lines) = self.archived_lines();
            let Some(page) = &mut self.tidying.archived else { return false };
            // What is typed goes to nothing under a dimmed window; a
            // command's keys are still a command.
            let typed = match event {
                Event::Key(key) => shortcut_of(key).is_none(),
                _ => matches!(event, Event::Text(_) | Event::Paste(_) | Event::Marked { .. }),
            };
            match page.input(event, &lines, size, scale, above, view) {
                Outcome::Stay => return typed || matches!(event, Event::Mouse(_) | Event::Scroll(_)),
                Outcome::Through => {
                    // The window is dimmed under the sheet: a press on it
                    // puts the sheet away and does nothing more.
                    if matches!(event, Event::Mouse(mouse) if mouse.kind == MouseKind::Down) {
                        self.tidying.archived = None;
                        view.request_frame();
                        return true;
                    }
                }
                Outcome::Close | Outcome::Head | Outcome::Gear => {
                    self.tidying.archived = None;
                    view.request_frame();
                    return true;
                }
                // The row itself does nothing: what brings one back is the
                // button that says so.
                Outcome::Row(_) => return true,
                Outcome::Menu(at) => {
                    if let (Some((computer, workspace)), Some(line)) = (rows.get(at).cloned(), lines.get(at)) {
                        let mut menu = Menu::new();
                        let id = workspace.clone();
                        menu.add("Restore", Offer::List(Action::Put { rows: vec![(computer, Row::Workspace(workspace))], how: How::Back }));
                        menu.rule();
                        for words in line.buttons.iter().skip(1) {
                            menu.add(*words, Offer::Delete(id.clone()));
                            if words.starts_with("Delete") {
                                menu.danger();
                            }
                        }
                        self.offer_at(view, menu, None);
                    }
                    return true;
                }
                Outcome::First(at) => {
                    if let Some((computer, workspace)) = rows.get(at).cloned() {
                        self.put_rows(view, vec![(computer, Row::Workspace(workspace))], How::Back);
                    }
                    return true;
                }
                Outcome::Other(at) => {
                    if let Some((_, workspace)) = rows.get(at).cloned() {
                        self.tidying.archived = None;
                        self.delete_workspace(view, &workspace);
                    }
                    return true;
                }
            }
        }
        // A toast's Undo.
        if let Event::Command(number) = event && self.undo_sleep(view, *number) {
            return true;
        }
        if let Event::Command(number) = event
            && let Some(at) = self.tidying.undos.iter().position(|(command, _)| command == number)
        {
            match self.tidying.undos.remove(at).1 {
                Back::Rows(asks) => self.tidying.sending.push(tidy::send(asks, view.waker())),
                Back::Group(computer, group) => self.group_again(view, &computer, &group),
                Back::Project(computer, root) => self.project_flag(view, &computer, &root, "archived", false),
                Back::Repository(computer, what) => self.repository_back(view, &computer, what),
            }
            view.request_frame();
            return true;
        }
        let Some(bar) = &mut self.bar else { return false };
        match event {
            // Esc lets go of the rows chosen.
            Event::Key(key) if key.kind == Some(KeyKind::Down) && key.code == 0x35 && !bar.picks().is_empty() => {
                bar.let_go();
                view.request_frame();
                true
            }
            Event::Mouse(mouse) if mouse.kind == MouseKind::Down && mouse.button == 0 && bar.owns(mouse.x) => {
                // On Linux Ctrl does here what ⌘ does on a Mac.
                let command = mouse.modifiers & modifiers::COMMAND != 0 || cfg!(target_os = "linux") && mouse.modifiers & modifiers::CONTROL != 0;
                let shift = mouse.modifiers & modifiers::SHIFT != 0;
                if (command || shift) && bar.pick_at(mouse.x, mouse.y, shift) {
                    view.request_frame();
                    return true;
                }
                // A plain press goes to one row: those chosen are let go.
                if !command && !shift && bar.on_place(mouse.x, mouse.y) && bar.let_go() {
                    view.request_frame();
                }
                false
            }
            _ => false,
        }
    }

    /// Something is on its way to a computer: what it says against it is
    /// told once it came.
    pub(super) fn sends(&mut self, told: mpsc::Receiver<Result<(), String>>) {
        self.tidying.sending.push(told);
    }

    /// Takes in what came, puts the toast away in time, asks again for the
    /// notifications where they changed, and rings what another part posted.
    pub(super) fn tend_tidy(&mut self, view: View) {
        let mut failed = None;
        self.tidying.sending.retain(|rx| match rx.try_recv() {
            Ok(Ok(())) => false,
            Ok(Err(reason)) => {
                failed = Some(reason);
                false
            }
            Err(mpsc::TryRecvError::Empty) => true,
            Err(mpsc::TryRecvError::Disconnected) => false,
        });
        if let Some(reason) = failed {
            self.toast_failed(view, reason);
            view.request_frame();
        }
        if !self.main() {
            return;
        }
        // The person's own sound is read when the settings name it, never
        // when it rings.
        if !self.control {
            self.player.want_own(self.settings.rings.sound().as_deref(), &view.waker());
            self.player.take_own();
        }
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
        self.tidying.elsewhere.retain(|of| of.awaits() || windows::shown(&of.computer));
        self.close_bell_without_list();
    }

    /// The computers whose news ring, as do questions that were snoozed
    /// there: the one in front here, and those that a window of its own is
    /// open for. Where that closed with an answer on its way, until it came.
    fn followed(&self) -> Vec<Connection> {
        let elsewhere = |name: &str| windows::shown(name) || self.tidying.elsewhere.iter().any(|of| of.computer == name && of.awaits());
        let others = self.fleet.every_bar().filter(|(name, .., answers)| *answers && elsewhere(name)).map(|(_, route, ..)| route.clone());
        std::iter::once(self.connection.clone()).chain(others).collect()
    }

    /// A computer told its notifications: what is new of them rings, and the
    /// bell counts and lists them where it is in front.
    fn notices_came(&mut self, view: View, route: &Connection, ring: &[Read]) {
        let notices = self.tidying.notices_of(route.name());
        // The kinds the Sidebar's count leaves out, as this list has them.
        let more = notices.list.iter().filter(|n| !n.read && !crate::notifications::FIRST_KINDS.contains(&n.kind)).count();
        if let Some(bar) = self.bar_of(route) {
            bar.notices_more = u32::try_from(more).unwrap_or(u32::MAX);
        }
        // Drawn anew only when an answer came: never a frame for nothing.
        if self.connection.same(route) {
            if let Some(bell) = &mut self.tidying.bell {
                bell.head = (self.tidying.notices.unread > 0).then_some("Mark All Read");
            }
            view.request_frame();
        }
        self.ring_notices(route, ring);
    }

    /// A question the person snoozed rings again when its time comes, as
    /// it rang when it was asked: once the row stands in the list again.
    fn ring_woken(&mut self, route: &Connection, rows: &[Row]) {
        let ids: Vec<u32> = self.bar_at(route).iter().flat_map(|bar| rows.iter().flat_map(|row| bar.asking(row))).collect();
        if !ids.is_empty() {
            self.deliver_alert(route, Alert { sound: alerts::Sound::Blocked, ids });
        }
    }

    /// The bell's list goes with the list it stands on.
    fn close_bell_without_list(&mut self) {
        if self.tidying.bell.is_some() && self.bar.is_none() {
            self.tidying.bell = None;
        }
    }

    /// A press on a row of the bell's list, which the window does that has
    /// what it tells of.
    fn press_notice(&mut self, view: View, notice: Read) {
        if let Some(there) = self.window_told(&notice) {
            let computer = self.connection.name().to_owned();
            return self.lead(view, there, &computer, move |there, view| there.press_notice(view, notice));
        }
        // Its page, if it has one on the web, opens as every link. All else
        // is on its computer.
        let web = web_link(&notice.link);
        let front = self.connection.name().to_owned();
        if (!web || crate::app::pull_marks::at(&notice.link).is_some()) && self.told_once_there(view, &front, &notice) {
            return;
        }
        if !self.go_to_notice(view, &notice) && web {
            self.open_link(view, None, &notice.link);
        }
    }

    /// Goes to what a notification of the computer in front tells of, which
    /// is read with it: a workspace's pull request in its own tab, else the
    /// Terminal or the workspace. Whether it was a pull request.
    pub(super) fn go_to_notice(&mut self, view: View, notice: &Read) -> bool {
        let computer = self.connection.name().to_owned();
        if !notice.read {
            self.tidy_action(view, Action::Read { computer: computer.clone(), number: Some(notice.number), read: true });
        }
        let open = notice.terminal != 0 && self.bar.as_ref().is_some_and(|bar| bar.has_terminal(notice.terminal));
        if open {
            let route = self.connection.clone();
            self.visit_terminal(view, &route, notice.terminal);
        }
        if self.open_pull_told(view, notice) {
            return true;
        }
        if !open && !notice.workspace.is_empty() {
            let workspace = self.bar.as_ref().map_or(&*notice.workspace, |bar| bar.projects.row_id(&notice.workspace)).to_owned();
            self.list_action(view, Action::Open { computer, workspace, terminal: None });
        }
        false
    }

    /// The pull request a notification tells of, in the tab of its
    /// workspace: what the computer itself saw is always of that one, what
    /// a program says only where the repository is the workspace's.
    fn open_pull_told(&mut self, view: View, notice: &Read) -> bool {
        let Some((_, number)) = crate::app::pull_marks::at(&notice.link) else { return false };
        if notice.kind != Kind::Checks || crate::notifications::from_program(&notice.about) {
            return self.open_pull_at(view, &notice.workspace, &notice.link);
        }
        // By a repository's own id it is that one's. By the workspace's, where
        // files go by repository, the link says whose it is.
        match self.bar.as_ref().and_then(|bar| bar.projects.row_of(&notice.workspace)) {
            Some(ws) if ws.by_repository() && ws.id == notice.workspace => return self.open_pull_at(view, &notice.workspace, &notice.link),
            Some(_) => {}
            None => return false,
        }
        self.open_pull_page_of(view, notice.workspace.clone(), number, notice.link.clone());
        true
    }

    /// The number a press on the system's notification of this comes back
    /// with: its Terminal's own, or one that leads to all it tells, where it
    /// is of a pull request or another computer is in front.
    fn number_shown(&mut self, route: &Connection, notice: &Read) -> u32 {
        if crate::app::pull_marks::at(&notice.link).is_none() && !route.remote() && self.connection.same(route) {
            return notice.terminal;
        }
        let number = u32::MAX - self.next_notification as u32;
        if self.tidying.shown.len() == SHOWN {
            self.tidying.shown.pop_front();
        }
        self.tidying.shown.push_back((number, route.name().to_owned(), notice.clone()));
        number
    }

    /// Goes to what a pressed notification of the system tells of, on its
    /// computer; whether it is one of these.
    pub(super) fn go_to_shown(&mut self, view: View, number: u32) -> bool {
        let Some((computer, notice)) = self.tidying.told_as(number).map(|(computer, notice)| (computer.to_owned(), notice.clone())) else { return false };
        self.go_to_told(view, &computer, &notice);
        true
    }

    /// Rings what parts posted, newest first, as the settings say: the
    /// agents' own ring as their Alerts do. A burst rings once: one sound,
    /// and the system's notifications of the newest few, where the window in
    /// front does not hold what they tell of.
    fn ring_notices(&mut self, route: &Connection, ring: &[Read]) {
        let now = crate::core::seconds();
        let front = windows::front();
        let posting = self.notifications.available() && self.notifications.auth() == Some(Auth::Granted);
        let (mut posted, mut sound) = (0, false);
        for notice in ring {
            let Some(loud) = self.plan_rings(route, notice) else { continue };
            let muted = self.bar_at(route).is_some_and(|bar| bar.workspace_muted(&notice.workspace) || notice.terminal != 0 && bar.terminal_muted(notice.terminal));
            let ways = tidy::ways(&self.settings.rings, notice.kind, muted, now);
            let sounds = loud && ways.has(Ways::SOUND) && self.settings.sounds;
            if ways.has(Ways::SYSTEM) && posting && !self.told_in_front(route, front.as_ref(), notice) {
                if posted < BURST {
                    posted += 1;
                    self.next_notification += 1;
                    let identifier = format!("moonship-notice-{}", self.next_notification);
                    // The newest alone carries the sound.
                    let carries = sounds && !std::mem::replace(&mut sound, true);
                    let (title, body) = shown(notice, &known(self.bar_at(route), notice));
                    let number = self.number_shown(route, notice);
                    self.notifications.post(&identifier, number, &title, &body, if carries { notify::Sound::Default } else { notify::Sound::None });
                    if let Some(rang) = self.tidying.rang.iter_mut().find(|rang| rang.computer == route.name() && rang.title == notice.title && rang.shown.is_none()) {
                        rang.shown = Some(identifier);
                    }
                }
                continue;
            }
            if sounds && !std::mem::replace(&mut sound, true) {
                self.play_alert(alerts::Sound::Done);
            }
        }
    }

    /// Whether news ring, and then whether they may sound. A plan is used
    /// on several computers and each tells of it by itself: what one told is
    /// not rung again for another. Where the computer in front is the later
    /// one, its notification takes the place of the other's, in silence.
    fn plan_rings(&mut self, route: &Connection, notice: &Read) -> Option<bool> {
        if !matches!(notice.kind, Kind::Renewed | Kind::Resets) {
            return Some(true);
        }
        let new = Rang { kind: notice.kind, computer: route.name().to_owned(), title: notice.title.clone(), account: self.account_told(route, notice), at: Instant::now(), shown: None };
        let front = self.connection.same(route);
        self.tidying.rang.retain(|rang| rang.at.elapsed() < ONE_PLAN);
        let Some(before) = self.tidying.rang.iter_mut().find(|rang| rang.again(&new)) else {
            self.tidying.rang.push(new);
            return Some(true);
        };
        let shown = before.shown.take_if(|_| front)?;
        *before = new;
        self.notifications.remove_delivered(&[shown]);
        Some(false)
    }

    /// Whose account news of a plan are of, as its agent named it on that
    /// computer: they have the title of its profile in theirs.
    fn account_told(&self, route: &Connection, notice: &Read) -> Option<(agents::Agent, String)> {
        let profiles = self.bar_at(route)?.projects.profiles.as_ref()?;
        let told = profiles.iter().filter(|profile| notice.title.contains(&profile.title)).max_by_key(|profile| profile.title.len())?;
        route.account(&told.id).filter(|account| !account.is_empty()).map(|account| (told.agent, account))
    }

    /// Plays an Alert's sound: the person's own file where the settings
    /// name one, at the loudness they chose.
    pub(super) fn play_alert(&mut self, sound: alerts::Sound) {
        self.sound_alert(Alert { sound, ids: Vec::new() });
    }

    /// Sounds an Alert: in control mode it is kept, with its Terminals, for
    /// the control channel's `alerts`.
    pub(super) fn sound_alert(&mut self, alert: Alert) {
        if self.control {
            self.sounded.push((alert, SystemTime::now()));
            return;
        }
        let sound = alert.sound;
        let volume = self.settings.rings.volume;
        let own = self.settings.rings.sound();
        if !own.is_some_and(|path| self.player.play_own(&path, volume)) {
            self.player.play_at(sound, volume);
        }
    }

    /// What an Alert rings, as the settings say of its kind: none for the
    /// Terminals whose workspace is muted. None where nothing is left.
    pub(super) fn alert_ways(&self, route: &Connection, alert: &Alert) -> Option<(Alert, Ways)> {
        let kind = match alert.sound {
            alerts::Sound::Done => Kind::Done,
            alerts::Sound::Blocked => Kind::Asks,
            alerts::Sound::Error => Kind::Failed,
            alerts::Sound::Limit => Kind::Limit,
        };
        let origin = if self.connection.same(route) { self.bar.as_ref() } else { self.fleet.bar(route) };
        let ids: Vec<u32> = alert.ids.iter().copied().filter(|&id| !origin.is_some_and(|bar| bar.terminal_muted(id))).collect();
        if ids.is_empty() {
            return None;
        }
        let ways = tidy::ways(&self.settings.rings, kind, false, crate::core::seconds());
        Some((Alert { sound: alert.sound, ids }, ways))
    }

    /// The Dock's number: the agents that wait unseen, of the kinds whose
    /// settings count them there, and not of a muted workspace.
    pub(super) fn dock_count(&self) -> usize {
        let rings = &self.settings.rings;
        let here = self.bar.as_ref().map_or(0, |bar| {
            bar.unseen_kinds().filter(|(kind, muted)| !muted && tidy::ways(rings, *kind, false, crate::core::seconds()).has(Ways::DOCK)).count()
        });
        here + self.fleet.waiting()
    }

    pub(super) fn draw_tidy(&self, view: View, over: &mut Vec<Mark<'_>>) {
        let (size, scale) = (self.size, self.glyphs.scale);
        let above = self.bar.as_ref().map_or(size.1 as i32, |bar| bar.above_foot());
        if let Some(bell) = &self.tidying.bell {
            let notices = &self.tidying.notices;
            let lines = tidy::bell_lines(&notices.list, |n| known(self.bar.as_ref(), n), &self.theme);
            let failed = if notices.loaded { None } else { notices.failed.as_deref() };
            let lines = if notices.loaded || failed.is_some() { lines } else { Vec::new() };
            let mut bell = bell;
            let loading;
            if !notices.loaded && failed.is_none() {
                loading = Floating::new(bell.anchor, bell.title, ("Loading…", "Asking this computer for its notifications."));
                bell = &loading;
            }
            bell.draw(&lines, &self.computer_title(), failed, size, scale, above, &self.theme, over);
        }
        if let Some(page) = &self.tidying.archived {
            let (_, lines) = self.archived_lines();
            page.draw(&lines, &format!("{} · kept whole until you delete one", self.computer_title()), None, size, scale, above, &self.theme, over);
        }
        if let Some(card) = &self.tidying.until
            && let Some(at) = card.draw(size, scale, &self.theme, over)
        {
            view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
        }
    }

    pub(super) fn describe_tidy(&self) -> String {
        let (size, scale) = (self.size, self.glyphs.scale);
        let above = self.bar.as_ref().map_or(size.1 as i32, |bar| bar.above_foot());
        let mut out = String::new();
        if let Some(bar) = &self.bar {
            let (revision, unread) = bar.notices();
            out.push_str(&format!("notifications {} 0 0 0 0 revision {revision} unread {unread}\n", self.connection.name()));
        }
        if let Some(bell) = &self.tidying.bell {
            let lines = tidy::bell_lines(&self.tidying.notices.list, |n| known(self.bar.as_ref(), n), &self.theme);
            out.push_str(&bell.describe("bell", &lines, size, scale, above));
        }
        if let Some(page) = &self.tidying.archived {
            let (_, lines) = self.archived_lines();
            out.push_str(&page.describe("archived", &lines, size, scale, above));
        }
        if let Some(card) = &self.tidying.until {
            out.push_str(&card.describe(size, scale));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::Agent;

    #[test]
    fn news_of_a_plan_are_the_same_from_another_computer_by_its_account_or_in_the_same_words() {
        let rang = |computer: &str, title: &str, account: Option<(Agent, &str)>| Rang { kind: Kind::Renewed, computer: computer.into(), title: title.into(), account: account.map(|(agent, who)| (agent, who.to_owned())), at: Instant::now(), shown: None };
        let mine = Some((Agent::Claude, "alex@northwind.example"));
        let work = rang("local", "Claude Code · Work can work again", mine);
        assert!(work.again(&rang("studio", "Claude Code · Job can work again", Some((Agent::Claude, "Alex@Northwind.example")))));
        // Another account of that name, and another agent's of that address.
        assert!(!work.again(&rang("studio", "Claude Code · Work can work again", Some((Agent::Claude, "kim@elsewhere.example")))));
        assert!(!work.again(&rang("studio", "Codex can work again", Some((Agent::Codex, "alex@northwind.example")))));
        // Where nobody told whose it is, by the words.
        assert!(work.again(&rang("studio", "Claude Code · Work can work again", None)));
        assert!(!work.again(&rang("studio", "Claude Code · Job can work again", None)));
        // A computer's own are each news, and so is a banked reset.
        assert!(!work.again(&rang("local", "Claude Code · Work can work again", mine)));
        assert!(!work.again(&Rang { kind: Kind::Resets, ..rang("studio", "Claude Code · Work can work again", mine) }));
        let Some(before) = Instant::now().checked_sub(ONE_PLAN) else { return };
        assert!(!Rang { at: before, ..work }.again(&rang("studio", "Claude Code · Work can work again", mine)));
    }
}

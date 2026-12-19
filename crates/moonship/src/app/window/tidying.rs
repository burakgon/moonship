//! The window's side of a tidy list and of the notifications: what a
//! press, a menu or a key does to rows, the toast that says it with Undo,
//! the rows chosen with ⌘ and Shift, the bell's list and the page of
//! archived workspaces, and what rings.
use super::menu::{Menu, Offer};
use super::*;
use crate::app::icons::Icon;
use crate::app::sidebar::{Action, Filter, How, Seeing};
use crate::app::tidy::{self, Floating, Line, Notices, Outcome, Toast, Until, UntilOutcome};
use crate::notifications::{Kind, Ways};
use crate::rows::{Put, Row};

#[derive(Default)]
pub(super) struct Tidying {
    toast: Option<Toast>,
    /// Asks on their way, and what they were about.
    sending: Vec<mpsc::Receiver<Result<(), String>>>,
    notices: Notices,
    bell: Option<Floating>,
    archived: Option<Floating>,
    until: Option<Until>,
    rings: Option<crate::app::rings::Page>,
    /// The rows of the computer in front that were snoozed, as last told:
    /// one whose time came while its agent asks rings again.
    snoozed: (String, Vec<(Row, u64)>),
}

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

/// Whether a notification's link is a page on the web, the one kind a
/// press opens.
fn web_link(link: &str) -> bool {
    let scheme = link.split_once("://").map(|(scheme, _)| scheme.to_ascii_lowercase());
    matches!(scheme.as_deref(), Some("http" | "https")) && !link.contains(char::is_whitespace)
}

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

impl Viewer {
    /// The connection to a computer by its name in the list.
    fn route_of(&self, computer: &str) -> Option<Connection> {
        if computer == self.connection.name() {
            return Some(self.connection.clone());
        }
        self.fleet.routes().into_iter().find(|route| route.name() == computer)
    }

    /// The rows a menu or a key acts on: those chosen with ⌘ or Shift where
    /// `row` is one of them, or `row` alone.
    fn rows_for(&self, row: Option<(String, Row)>) -> Vec<(String, Row)> {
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
                let rows = self.rows_for(Some((computer, row)));
                self.snooze_menu(view, rows);
            }
            Action::Shelf { computer, project } => {
                if let Some(bar) = &mut self.bar {
                    bar.shelf(&computer, &project);
                }
            }
            Action::Filter => self.filter_menu(view),
            Action::See(seeing) => {
                if let Some(bar) = &mut self.bar {
                    bar.see(seeing);
                }
            }
            Action::Bell => self.toggle_bell(view),
            Action::Chosen => {}
            Action::LetGo => {
                if let Some(bar) = &mut self.bar {
                    bar.let_go();
                }
            }
            Action::Issues => {
                if let Some(command) = crate::app::sidebar::foot_row::issues_command() {
                    self.handle(view, Event::Command(command as isize));
                }
            }
            Action::Tasks => {
                if let Some(command) = crate::app::sidebar::foot_row::tasks_command() {
                    self.handle(view, Event::Command(command as isize));
                }
            }
            Action::Put { rows, how } => self.put_rows(view, rows, how),
            Action::Read { computer, number, read } => {
                let words = match number {
                    Some(number) => vec![if read { "read" } else { "unread" }.to_owned(), number.to_string()],
                    None => vec!["read".to_owned(), "all".to_owned()],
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
            Command::Snooze if !rows.is_empty() => self.snooze_menu(view, rows),
            Command::Archive if !rows.is_empty() => {
                let how = if self.all_put(&rows, |put| put == Put::Archived) { How::Back } else { How::Archive };
                self.put_rows(view, rows, how);
            }
            Command::MuteWorkspace if !rows.is_empty() => {
                let muted = rows.iter().all(|(computer, row)| self.bar.as_ref().and_then(|bar| bar.muted_of(computer, row)).is_some_and(|(_, muted)| muted));
                self.put_rows(view, rows, How::Mute(!muted));
            }
            Command::Notifications => self.toggle_bell(view),
            Command::ArchivedWorkspaces => self.open_archived(view),
            Command::NotificationSettings => self.open_rings(view),
            _ => self.toast(Toast::failed("Choose a workspace or an agent in the list first.".into())),
        }
        view.request_frame();
    }

    /// Puts rows where the person chose, says so with Undo, and lets go of
    /// the rows chosen.
    fn put_rows(&mut self, view: View, rows: Vec<(String, Row)>, how: How) {
        match how {
            How::SnoozeMenu => return self.snooze_menu(view, rows),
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
        // Rows whose agent asks are not put out of sight: they stay.
        let mut stayed = 0;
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
                How::Archive if !matches!(row, Row::Workspace(_)) => continue,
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
                self.toast(Toast::failed(stayed_words(stayed, rows.len())));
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
        let words = if stayed > 0 { format!("{words}. {}", stayed_words(stayed, rows.len())) } else { words };
        self.tidying.sending.push(tidy::send(asks, view.waker()));
        if let Some(bar) = &mut self.bar {
            bar.let_go();
        }
        self.toast(Toast::new(words, undo));
    }

    fn toast(&mut self, toast: Toast) {
        self.tidying.toast = Some(toast);
    }

    /// The times a row is snoozed until, as a menu: under the row's own
    /// button where it was pressed.
    fn snooze_menu(&mut self, view: View, rows: Vec<(String, Row)>) {
        if rows.is_empty() {
            return;
        }
        let mut menu = Menu::new();
        let now = crate::core::seconds();
        if self.all_put(&rows, |put| matches!(put, Put::Snoozed(_))) {
            menu.add("Wake Now", Offer::List(Action::Put { rows: rows.clone(), how: How::Back }));
            menu.rule();
        }
        for (words, after) in snoozes(now) {
            let until = crate::app::sidebar::tidy::until_words(now + after, now);
            let until = until.strip_prefix("Tomorrow ").unwrap_or(&until);
            menu.add(format!("{words} · {until}"), Offer::List(Action::Put { rows: rows.clone(), how: How::Snooze(after) }));
        }
        menu.rule();
        menu.add("Until a Time…", Offer::List(Action::Put { rows, how: How::SnoozeUntil }));
        self.offer_at(view, menu, None);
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

    /// The items a row's menu gains: Done, Snooze, Mute, and Archive beside
    /// Delete, saying it deletes nothing; for all the rows chosen where it
    /// is one of them.
    pub(super) fn tidy_items(&self, menu: &mut Menu, computer: &str, row: Row) {
        let Some(bar) = &self.bar else { return };
        let Some(row) = bar.row_for(computer, row) else { return };
        let rows = self.rows_for(Some((computer.to_owned(), row.clone())));
        let many = if rows.len() > 1 { format!(" {} Rows", rows.len()) } else { String::new() };
        let put = |how: How| Offer::List(Action::Put { rows: rows.clone(), how });
        // One row's items show their keys; many rows' say how many.
        let one = rows.len() == 1;
        let item = |menu: &mut Menu, title: &'static str, offer: Offer, key: &'static str, held: usize| {
            if one {
                menu.command(title, offer, key, held);
            } else {
                let (head, tail) = title.split_once(' ').unwrap_or((title, ""));
                menu.add(format!("{head}{many} {tail}").trim_end().to_owned(), offer);
            }
        };
        menu.rule();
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
        if self.all_put(&rows, |put| put == Put::Done) {
            item(menu, "Mark as Not Done", put(How::Back), "s", modifiers::COMMAND | modifiers::SHIFT);
        } else {
            item(menu, "Mark as Done", put(How::Done), "s", modifiers::COMMAND | modifiers::SHIFT);
        }
        if self.all_put(&rows, |put| matches!(put, Put::Snoozed(_))) {
            menu.add(format!("Wake{many} Now"), put(How::Back));
        }
        if one {
            menu.command("Snooze…", put(How::SnoozeMenu), "s", modifiers::CONTROL | modifiers::COMMAND);
        } else {
            menu.add(format!("Snooze{many}…"), put(How::SnoozeMenu));
        }
        if let Some((_, muted)) = bar.muted_of(computer, &row) {
            menu.add(if muted { "Unmute Notifications" } else { "Mute Notifications" }, put(How::Mute(!muted)));
        }
        if rows.iter().all(|(_, row)| matches!(row, Row::Workspace(_))) {
            if self.all_put(&rows, |put| put == Put::Archived) {
                menu.add(format!("Restore{many}"), put(How::Back));
            } else {
                item(menu, "Archive (Deletes Nothing)", put(How::Archive), "a", modifiers::CONTROL | modifiers::COMMAND);
            }
        }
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

    /// The page of what rings.
    pub(super) fn open_rings(&mut self, view: View) {
        self.tidying.bell = None;
        self.tidying.archived = None;
        self.tidying.until = None;
        self.tidying.rings = Some(crate::app::rings::Page::new(&self.settings.rings));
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

    /// Events for what tidy shows over the window, and the presses with ⌘
    /// or Shift that choose rows.
    pub(super) fn tidy_input(&mut self, view: View, event: &Event) -> bool {
        let (size, scale) = (self.size, self.glyphs.scale);
        let above = self.bar.as_ref().map_or(size.1 as i32, |bar| bar.above_foot());
        // The page of what rings holds every key and press.
        if let Some(page) = &mut self.tidying.rings {
            if !matches!(event, Event::Key(_) | Event::Text(_) | Event::Paste(_) | Event::Marked { .. } | Event::Mouse(_) | Event::Scroll(_)) {
                return false;
            }
            use crate::app::rings::Outcome as Rang;
            match page.input(event, &self.settings.rings, size, scale, view) {
                Rang::Stay => {}
                Rang::Close => self.tidying.rings = None,
                Rang::Play => self.play_alert(alerts::Sound::Done),
                Rang::Write(name, value) => {
                    let written = self.write_setting(view, name, &value).is_ok();
                    if let Some(page) = &mut self.tidying.rings {
                        page.read(&self.settings.rings);
                        if written && page.closing {
                            self.tidying.rings = None;
                        }
                    }
                }
            }
            return true;
        }
        // The card that asks until when holds every key and press.
        if let Some(card) = &mut self.tidying.until {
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
            let lines = tidy::bell_lines(&self.tidying.notices.list, &self.theme);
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
                Outcome::Row(at) | Outcome::Other(at) => {
                    let Some(notice) = self.tidying.notices.list.get(at).cloned() else { return true };
                    self.tidying.bell = None;
                    let computer = self.connection.name().to_owned();
                    if !notice.read {
                        self.tidy_action(view, Action::Read { computer: computer.clone(), number: Some(notice.number), read: true });
                    }
                    // Where it is of comes in front; its page, if it has
                    // one on the web, opens beside it.
                    if notice.terminal != 0 && self.bar.as_ref().is_some_and(|bar| bar.has_terminal(notice.terminal)) {
                        let route = self.connection.clone();
                        self.visit_terminal(view, &route, notice.terminal);
                    } else if !notice.workspace.is_empty() {
                        self.list_action(view, Action::Open { computer, workspace: notice.workspace, terminal: None });
                    }
                    if web_link(&notice.link) {
                        self.open_notice_link(view, &notice.link);
                    }
                    view.request_frame();
                    return true;
                }
                Outcome::Menu(at) => {
                    let Some(notice) = self.tidying.notices.list.get(at) else { return true };
                    let computer = self.connection.name().to_owned();
                    let mut menu = Menu::new();
                    menu.add(if notice.read { "Mark as Unread" } else { "Mark as Read" }, Offer::List(Action::Read { computer: computer.clone(), number: Some(notice.number), read: !notice.read }));
                    menu.add("Mark All Read", Offer::List(Action::Read { computer, number: None, read: true }));
                    self.offer_at(view, menu, None);
                    return true;
                }
            }
        }
        if self.tidying.archived.is_some() {
            let (rows, lines) = self.archived_lines();
            let Some(page) = &mut self.tidying.archived else { return false };
            match page.input(event, &lines, size, scale, above, view) {
                Outcome::Stay => return matches!(event, Event::Mouse(_) | Event::Scroll(_)),
                Outcome::Through => {
                    if matches!(event, Event::Mouse(mouse) if mouse.kind == MouseKind::Down) {
                        self.tidying.archived = None;
                        view.request_frame();
                    }
                }
                Outcome::Close | Outcome::Head | Outcome::Gear => {
                    self.tidying.archived = None;
                    view.request_frame();
                    return true;
                }
                Outcome::Row(at) | Outcome::Menu(at) => {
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
        if let Some(toast) = &mut self.tidying.toast {
            match toast.input(event, size, scale, above, view) {
                Some(true) => {
                    let undo = std::mem::take(&mut toast.undo);
                    self.tidying.toast = None;
                    self.tidying.sending.push(tidy::send(undo, view.waker()));
                    view.request_frame();
                    return true;
                }
                Some(false) => return true,
                None => {}
            }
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
                let (command, shift) = (mouse.modifiers & modifiers::COMMAND != 0, mouse.modifiers & modifiers::SHIFT != 0);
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
            self.toast(Toast::failed(reason));
            view.request_frame();
        }
        if let Some(toast) = &self.tidying.toast {
            let left = toast.until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                self.tidying.toast = None;
                view.request_frame();
            } else {
                view.waker().wake_after(left + Duration::from_millis(10));
            }
        }
        if let Some(bar) = &mut self.bar {
            let (revision, unread) = bar.notices();
            if bar.foot.tell_unread(unread) {
                view.request_frame();
            }
            self.tidying.notices.tend(&self.connection, revision, &view.waker());
        }
        self.ring_woken(view);
        // The person's own sound is read when the settings name it, never
        // when it rings.
        if !self.control {
            self.player.want_own(self.settings.rings.sound().as_deref(), &view.waker());
            self.player.take_own();
        }
        // Drawn anew only when an answer came: never a frame for nothing.
        let Some(ring) = self.tidying.notices.take() else { return self.close_bell_without_list() };
        if let Some(bell) = &mut self.tidying.bell {
            bell.head = (self.tidying.notices.unread > 0).then_some("Mark All Read");
        }
        view.request_frame();
        self.ring_notices(view, &ring);
        self.close_bell_without_list();
    }

    /// A question the person snoozed rings again when its time comes, as
    /// it rang when it was asked: once the row stands in the list again.
    fn ring_woken(&mut self, view: View) {
        let Some(bar) = &self.bar else { return };
        let computer = self.connection.name().to_owned();
        let now = bar.snoozed();
        if self.tidying.snoozed.0 != computer {
            self.tidying.snoozed = (computer, now);
            return;
        }
        if self.tidying.snoozed.1 == now {
            return;
        }
        let clock = crate::core::seconds();
        let before = std::mem::replace(&mut self.tidying.snoozed.1, now);
        // Woken by its time, not by Wake Now: what was snoozed until now.
        let ids: Vec<u32> = before
            .iter()
            .filter(|(row, until)| *until <= clock + 5 && !self.tidying.snoozed.1.iter().any(|(still, _)| still == row))
            .flat_map(|(row, _)| bar.asking(row))
            .collect();
        if !ids.is_empty() {
            let route = self.connection.clone();
            self.deliver_alert(view, &route, Alert { sound: alerts::Sound::Blocked, ids });
        }
    }

    /// Opens a notification's page: in Moonship's browser beside the
    /// Terminal in front, where there is one here; else in the system's.
    fn open_notice_link(&mut self, view: View, link: &str) {
        let opener = self.bar.as_ref().and_then(|bar| bar.selection());
        if self.has_browser()
            && let Some(opener) = opener
            && self.open_page(view, opener, Some(link), crate::app::sidebar::Opening::Link(opener)).is_ok()
        {
            return;
        }
        self.open(link);
    }

    /// The bell's list goes with the list it stands on.
    fn close_bell_without_list(&mut self) {
        if self.tidying.bell.is_some() && self.bar.is_none() {
            self.tidying.bell = None;
        }
    }

    /// Rings what parts posted, newest first, as the settings say: the
    /// agents' own ring as their Alerts do. A burst rings once: one sound,
    /// and the system's notifications of the newest few.
    fn ring_notices(&mut self, view: View, ring: &[crate::notifications::Read]) {
        let now = crate::core::seconds();
        let front = self.in_front(view);
        let posting = !front && self.notifications.available() && self.notifications.auth() == Some(Auth::Granted);
        let (mut posted, mut sound) = (0, false);
        for notice in ring {
            let muted = self.bar.as_ref().is_some_and(|bar| bar.workspace_muted(&notice.workspace) || notice.terminal != 0 && bar.terminal_muted(notice.terminal));
            let ways = tidy::ways(&self.settings.rings, notice.kind, muted, now);
            let sounds = ways.has(Ways::SOUND) && self.settings.sounds;
            if ways.has(Ways::SYSTEM) && posting {
                if posted < BURST {
                    posted += 1;
                    self.next_notification += 1;
                    let identifier = format!("moonship-notice-{}", self.next_notification);
                    // The newest alone carries the sound.
                    let carries = sounds && !std::mem::replace(&mut sound, true);
                    // A program's says where it came from before its words.
                    let title = match crate::notifications::from_program(&notice.about) {
                        true => crate::notifications::clip(&format!("{}: {}", notice.about, notice.title), crate::notifications::TITLE),
                        false => notice.title.clone(),
                    };
                    self.notifications.post(&identifier, notice.terminal, &title, &notice.body, if carries { notify::Sound::Default } else { notify::Sound::None });
                }
                continue;
            }
            if sounds && !std::mem::replace(&mut sound, true) {
                self.play_alert(alerts::Sound::Done);
            }
        }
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
        if let Some(toast) = &self.tidying.toast {
            toast.draw(size, scale, above, &self.theme, over);
        }
        if let Some(bell) = &self.tidying.bell {
            let notices = &self.tidying.notices;
            let lines = tidy::bell_lines(&notices.list, &self.theme);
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
        if let Some(page) = &self.tidying.rings
            && let Some(at) = page.draw(&self.settings.rings, self.settings.sounds, size, scale, &self.theme, over)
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
        if let Some(toast) = &self.tidying.toast {
            out.push_str(&toast.describe(size, scale, above));
        }
        if let Some(bell) = &self.tidying.bell {
            let lines = tidy::bell_lines(&self.tidying.notices.list, &self.theme);
            out.push_str(&bell.describe("bell", &lines, size, scale, above));
        }
        if let Some(page) = &self.tidying.archived {
            let (_, lines) = self.archived_lines();
            out.push_str(&page.describe("archived", &lines, size, scale, above));
        }
        if let Some(card) = &self.tidying.until {
            out.push_str(&card.describe(size, scale));
        }
        if let Some(page) = &self.tidying.rings {
            out.push_str(&page.describe(&self.settings.rings, size, scale));
        }
        out
    }
}

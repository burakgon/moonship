//! A scheduled task's row in the list (0.31): one row a task, not one a
//! run. It stands in its project, in place of the workspaces its runs
//! made, with its name, how many runs it had and how its last one went. A
//! press opens the last run's conversation. What it reads is the tasks
//! part's (`TaskRows`); the window tells it here as lines.
use super::*;

/// A task as its row draws it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TaskLine {
    pub id: String,
    pub name: String,
    /// The folder of its project, as the list's projects have it.
    pub folder: String,
    /// "3 runs", and "Sat 09:00 · Done".
    pub count: String,
    pub last: String,
    /// Its last run failed: the second line is in red.
    pub failed: bool,
    /// The workspaces its runs made, which have no rows of their own.
    pub workspaces: Vec<String>,
    /// Where a press goes: the last run's Terminal, where it is open.
    pub terminal: Option<u32>,
    /// Else its conversation, as Resume a Conversation opens it.
    pub agent: String,
    pub session: String,
    pub chat: bool,
}

impl Bar {
    /// Tells the tasks of the computer in front: whether that changes the
    /// list.
    pub fn tell_tasks(&mut self, tasks: Vec<TaskLine>) -> bool {
        if self.tasks == tasks {
            return false;
        }
        self.tasks = tasks;
        self.measured = false;
        self.lay_out_list();
        true
    }

    /// Whether workspace `id` of group `at` is a task's run, whose row the
    /// task's stands in place of.
    pub(super) fn task_hides(&self, at: usize, id: &str) -> bool {
        self.list.groups.get(at).is_some_and(|group| group.name == self.list.active) && self.tasks.iter().any(|task| task.workspaces.iter().any(|ws| ws == id))
    }

    /// The tasks whose rows stand in the project block of group `at`
    /// beginning at `row`: those of its folder, and those whose runs made a
    /// workspace there.
    pub(super) fn tasks_in(&self, at: usize, row: usize) -> Vec<usize> {
        let Some(group) = self.list.groups.get(at).filter(|group| group.name == self.list.active) else { return Vec::new() };
        let block = group.block(row);
        let Some(first) = block.first() else { return Vec::new() };
        let here = |task: &TaskLine| task.folder == first.root || block.iter().any(|entry| task.workspaces.contains(&entry.workspace));
        self.tasks.iter().enumerate().filter(|(_, task)| here(task)).map(|(index, _)| index).collect()
    }

    /// Draws a task's row: the clock, its name and how many runs it had;
    /// under them how its last run went.
    pub(super) fn task_marks(&self, index: usize, r: Rect, over: bool, theme: &Theme, p: &mut Paint<'_, '_>) {
        let Some(task) = self.tasks.get(index) else { return };
        let c = &theme.chrome;
        if over {
            p.fill(r, 9., c.hover);
        }
        let icon = Rect { x: r.x + p.px(10.), y: r.y + p.px(6.), width: p.px(16.), height: p.px(16.) };
        p.icon(icon, Icon::Clock, if over { c.label } else { c.secondary });
        let x = r.x + p.px(36.);
        let end = r.x + r.width - p.px(10.);
        let upper = Rect { x, y: r.y + p.px(2.), width: end - x, height: p.px(22.) };
        let count = self.wide(Style::Age, &task.count);
        let name_room = (upper.width - count - p.px(8.)).max(0);
        p.text(Rect { width: name_room, ..upper }, &task.name, Style::Tab, Align::Start, c.label);
        p.text(Rect { x: end - count, width: count, ..upper }, &task.count, Style::Age, Align::End, c.tertiary);
        let lower = Rect { x, y: r.y + p.px(22.), width: end - x, height: p.px(18.) };
        let ink = if task.failed { theme.status_label("error") } else { c.secondary };
        p.text(lower, &task.last, Style::Note, Align::Start, ink);
    }
}

/// The tasks of this computer as their rows say them, read from its own
/// tasks and their histories: until the tasks part's reading of a
/// computer's answer stands in its place, the computer in front when it is
/// this one (0.31).
pub fn local(has_terminal: impl Fn(u32) -> bool) -> Vec<TaskLine> {
    use crate::tasks::store::{End, Place};
    let book = crate::tasks::store::read();
    let now = crate::core::seconds();
    book.tasks
        .iter()
        .map(|task| {
            let runs: Vec<_> = crate::tasks::store::history(&task.id).into_iter().filter(|run| run.end != End::Missed).collect();
            let last = runs.last();
            let ended = |end: End| match end {
                End::Running => "Running",
                End::Asking => "Waits for you",
                End::Done | End::Quiet => "Done",
                End::Failed => "Failed",
                End::Stopped => "Stopped",
                End::Skipped => "Skipped",
                End::Missed => "Missed",
                End::Paused => "Paused",
            };
            let last_words = last.map_or_else(
                || if task.on { "Not run yet".to_owned() } else { "Off".to_owned() },
                |run| format!("{} · {}", when(u64::try_from(run.slot.max(run.began)).unwrap_or(0), now), ended(run.end)),
            );
            let folder = match &task.place {
                Place::New { folder, .. } | Place::Conversation { folder, .. } => folder.clone(),
            };
            let mut workspaces: Vec<String> = runs.iter().rev().map(|run| run.workspace.clone()).filter(|id| !id.is_empty()).collect();
            workspaces.dedup();
            TaskLine {
                id: task.id.clone(),
                name: if task.name.is_empty() { "Scheduled task".to_owned() } else { task.name.clone() },
                folder,
                count: match runs.len() {
                    1 => "1 run".to_owned(),
                    n => format!("{n} runs"),
                },
                last: last_words,
                failed: last.is_some_and(|run| run.end == End::Failed),
                workspaces,
                terminal: last.map(|run| run.terminal).filter(|&id| id != 0 && has_terminal(id)),
                agent: last.map(|run| run.agent.clone()).unwrap_or_default(),
                session: last.map(|run| run.session.clone()).unwrap_or_default(),
                chat: last.is_some_and(|run| !run.chat.is_empty()),
            }
        })
        .collect()
}

/// When a run was, short, by this computer's clock: "Today 09:00",
/// "Yesterday 09:00", "Sat 09:00" within the week, else "19 Dec 09:00", as
/// the tasks part tells it.
pub fn when(at: u64, now: u64) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"]; // 1970-01-01 was a Thursday.
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let offset = crate::sys::utc_offset(at);
    let (at, now) = (at as i64 + offset, now as i64 + offset);
    let day = at.div_euclid(86_400);
    let minutes = at.rem_euclid(86_400) / 60;
    let clock = format!("{:02}:{:02}", minutes / 60, minutes % 60);
    match now.div_euclid(86_400) - day {
        ..=0 => format!("Today {clock}"),
        1 => format!("Yesterday {clock}"),
        2..=6 => format!("{} {clock}", DAYS[day.rem_euclid(7) as usize]),
        _ => {
            let (_, month, date) = crate::crash::civil(day.max(0) as u64);
            format!("{date} {} {clock}", MONTHS[(month as usize).clamp(1, 12) - 1])
        }
    }
}

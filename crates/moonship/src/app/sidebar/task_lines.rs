//! A scheduled task's row in the list (0.31): one row a task, not one a
//! run. It stands in its project, in place of the workspaces its runs
//! made, or beside the one its conversation is in, with its name, how many
//! runs it had and how its last one went. A press opens the last run's
//! conversation. What it reads is the tasks part's (`TaskRows`); the
//! window tells it here as lines.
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
    /// The workspaces its runs were in, and whether they made them: those
    /// have no rows of their own.
    pub workspaces: Vec<String>,
    pub makes: bool,
    /// Where a press goes: the last run's Terminal, where it is open.
    pub terminal: Option<u32>,
    /// Else its conversation, as Resume a Conversation opens it.
    pub agent: String,
    pub session: String,
    pub chat: bool,
}

impl TaskLine {
    /// Whether there is a last run to open: its Terminal, or the
    /// conversation it kept.
    pub fn opens(&self) -> bool {
        self.terminal.is_some() || !self.session.is_empty()
    }
}

impl Bar {
    /// Whether Terminal `id` holds the conversation of a task's run, which
    /// went to `chat`, kept as `session`, in `workspace`. Most runs end
    /// their Terminal, and once the computer was started anew its number is
    /// another one's.
    pub fn holds_run(&self, id: u32, chat: &str, session: &str, workspace: &str) -> bool {
        if id == 0 || !self.has_terminal(id) {
            return false;
        }
        match (self.chat_of(id), self.talk_of(id)) {
            (Some(now), _) if !chat.is_empty() => now == chat,
            (_, Some(now)) if !session.is_empty() => now == session,
            // It never came to talk, or its agent is not told apart: by
            // the workspace it was made in.
            _ => self.workspace_id(id) == Some(workspace) && (session.is_empty() || self.agent_in(id).is_some()),
        }
    }

    /// Tells the tasks of the computer in front: whether that changes the
    /// list. They are of projects: in the window of a workspace none has a
    /// row, and a workspace that one made has its own.
    pub fn tell_tasks(&mut self, mut tasks: Vec<TaskLine>) -> bool {
        if matches!(self.holds, Holds::Workspace(_)) {
            tasks.clear();
        }
        if self.tasks == tasks {
            return false;
        }
        self.tasks = tasks;
        self.measured = false;
        self.lay_out_list();
        true
    }

    /// Whether a workspace of group `at` was made by a run of a task, whose
    /// row stands in place of it: a project's own folder never was.
    pub(super) fn task_hides(&self, at: usize, entry: &list::Entry) -> bool {
        !entry.own
            && self.list.groups.get(at).is_some_and(|group| group.name == self.list.active)
            && self.tasks.iter().any(|task| task.makes && task.workspaces.contains(&entry.workspace))
    }

    /// The tasks whose rows stand in the project block of group `at`
    /// beginning at `row`: those of its folder, those of a conversation in
    /// the folder of a workspace there, and those whose runs were in one.
    pub(super) fn tasks_in(&self, at: usize, row: usize) -> Vec<usize> {
        let Some(group) = self.list.groups.get(at).filter(|group| group.name == self.list.active) else { return Vec::new() };
        let block = group.block(row);
        let Some(first) = block.first() else { return Vec::new() };
        let folder = |entry: &list::Entry| self.projects.workspaces.iter().find(|ws| ws.id == entry.workspace).map(|ws| &ws.folder);
        let here = |task: &TaskLine| task.folder == first.root || block.iter().any(|entry| task.workspaces.contains(&entry.workspace) || folder(entry) == Some(&task.folder));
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


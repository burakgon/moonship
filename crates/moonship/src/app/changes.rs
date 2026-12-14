//! Git review stays attached to its opening terminal, including when
//! another computer has a terminal with the same number.
mod diff;
mod find;
mod history;
mod input;
mod layout;
mod notes;
#[cfg(test)]
mod tests;
use super::{connection::Connection, search::fold, text_field::TextField};
use crate::{
    directory::Provider,
    review::{self, Answer, Call, File, List},
};
use desktop::window::View;
use diff::{Diff, Kind, Row};
pub use notes::{Notebooks, Origin};
use std::sync::{Arc, mpsc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Close,
    Refresh,
    Files,
    OpenFile,
    Search,
    Find,
    AllFiles,
    EndFind,
    NextMatch,
    PrevMatch,
    Clear,
    History,
    Current,
    Branches,
    Commits,
    Revision(usize),
    HistoryFilter,
    ClearHistory,
    File(usize),
    Line(usize),
    Extend(usize),
    Comment,
    CommentAt(usize),
    Edit(usize),
    Remove(usize),
    Notes,
    Save,
    Undo,
    Body,
    Scope(Option<bool>),
    Previous,
    Next,
    Copy,
    Stage,
    Cancel,
    Confirm,
    Draft,
    Agent(usize),
    Earlier,
    Later,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Modal {
    None,
    Confirm,
    Agent,
    Notes,
    Edit,
    History,
}

pub enum Outcome {
    Stay,
    Close,
    Draft(Provider, String),
    File(String, usize),
}

#[derive(Debug)]
enum Page {
    List(List),
    Patch(Diff),
    Updated,
}

struct Pending {
    call: Call,
    receiver: mpsc::Receiver<Result<Page, &'static str>>,
}

pub struct Changes {
    pub id: u32,
    pub folder: String,
    pub connection: Connection,
    call: Call,
    history: history::History,
    list: Option<List>,
    filtered: Vec<usize>,
    filter: TextField,
    find: find::Find,
    pending: Option<Pending>,
    diff: Option<Arc<Diff>>,
    file: Option<File>,
    selected: Option<usize>,
    anchor: Option<usize>,
    dragging: bool,
    scope: Option<bool>,
    review: notes::Review,
    from_notes: bool,
    rows: Vec<Row>,
    columns: usize,
    scroll: f64,
    files_scroll: f64,
    modal: Modal,
    agents: Vec<Provider>,
    agent: usize,
    hovering: Option<Action>,
    pressed: Option<Action>,
    searching: bool,
    detail: bool,
    problem: Option<&'static str>,
    notice: Option<String>,
}

impl Changes {
    pub fn open(view: View, id: u32, folder: String, connection: Connection) -> Self {
        let mut ui = Self::new(id, folder, connection);
        ui.refresh(view);
        ui
    }
    fn new(id: u32, folder: String, connection: Connection) -> Self {
        Self {
            id,
            call: Call::list(id, &folder),
            history: history::History::default(),
            folder,
            connection,
            list: None,
            filtered: vec![],
            filter: TextField::new(String::new(), false),
            find: find::Find::default(),
            pending: None,
            diff: None,
            file: None,
            selected: None,
            anchor: None,
            dragging: false,
            scope: None,
            review: notes::Review::default(),
            from_notes: false,
            rows: vec![],
            columns: 0,
            scroll: 0.,
            files_scroll: 0.,
            modal: Modal::None,
            agents: vec![],
            agent: 0,
            hovering: None,
            pressed: None,
            searching: false,
            detail: false,
            problem: None,
            notice: None,
        }
    }

    fn busy(&self) -> bool {
        self.pending.as_ref().is_some_and(|p| p.call.applying())
    }

    fn request(&mut self, view: View, call: Call) {
        self.problem = None;
        self.pressed = None;
        let connection = self.connection.clone();
        let wake = view.waker();
        let (send, receiver) = mpsc::channel();
        self.pending = Some(Pending { call, receiver });
        let work = std::thread::Builder::new()
            .name("changes".into())
            .spawn(move || {
                let load = || {
                    if connection.stale() || connection.retired() {
                        return Err("Computer disconnected. Reopen Changes when it returns.");
                    }
                    let stream = connection
                        .stream(false)
                        .map_err(|_| "Computer unavailable. Refresh to try again.")?;
                    match review::run(stream, connection.remote(), call)? {
                        Answer::Files(l) => Ok(Page::List(l)),
                        Answer::Catalog(_) => {
                            Err("Unexpected history response. Refresh the changes.")
                        }
                        Answer::Preview(p) => Diff::read(p).map(Page::Patch),
                        Answer::Updated => Ok(Page::Updated),
                    }
                };
                if send.send(load()).is_ok() {
                    wake.wake()
                }
            });
        if work.is_err() {
            self.pending = None;
            self.problem = Some("Could not start review. Try again.")
        }
        view.request_frame()
    }

    fn refresh(&mut self, view: View) {
        if self.busy() {
            return;
        }
        self.modal = Modal::None;
        self.find.close();
        self.clear_diff();
        self.list = None;
        self.filtered.clear();
        if self.folder.is_empty() {
            self.problem = Some("Folder unavailable. Open a terminal in a project first.");
            return;
        }
        self.request(view, self.call);
    }

    fn clear_diff(&mut self) {
        self.diff = None;
        self.selected = None;
        self.dragging = false;
        self.anchor = None;
        self.rows.clear();
        self.scroll = 0.;
        self.columns = 0;
    }

    pub fn wake(&mut self, view: View) {
        self.poll_history(view);
        self.find_wake(view);
        let Some(p) = &self.pending else { return };
        let result = match p.receiver.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Err("Connection lost. Refresh to check the changes."),
            Ok(r) => r,
        };
        let call = p.call;
        self.pending = None;
        self.pressed = None;
        self.hovering = None;
        match result {
            Ok(Page::List(list)) => {
                self.list = Some(list);
                self.refilter();
                if self.filtered.is_empty() {
                    self.detail = false;
                    self.file = None
                } else {
                    let at = self.current().unwrap_or(0);
                    self.choose(view, at, self.detail);
                }
            }
            Ok(Page::Patch(d)) => {
                if self.file.as_ref() == Some(&d.patch.file) {
                    self.diff = Some(Arc::new(d));
                    if self.find.open {
                        self.scan(view);
                    }
                } else {
                    self.problem = Some("The file list changed. Refresh to review it again.")
                }
            }
            Ok(Page::Updated) => {
                if let Some(f) = self.file.as_mut() {
                    f.staged = !f.staged;
                    self.notice = Some(format!(
                        "{} {}",
                        if f.staged { "Staged" } else { "Unstaged" },
                        diff::visible(f.path.rsplit('/').next().unwrap_or(""))
                    ));
                }
                self.detail = false;
                self.refresh(view)
            }
            Err(error) => {
                if call.applying() {
                    self.clear_diff()
                }
                self.notice = None;
                self.problem = Some(error);
                if self.find.open && self.find.all {
                    self.scan(view)
                }
            }
        }
        view.request_frame()
    }

    fn current(&self) -> Option<usize> {
        let list = self.list.as_ref()?;
        let file = self.file.as_ref()?;
        self.filtered
            .iter()
            .position(|&i| list.files[i].path == file.path && list.files[i].staged == file.staged)
    }
    fn refilter(&mut self) {
        let Some(list) = self.list.as_ref() else {
            return;
        };
        let query = fold(&self.filter.value);
        self.filtered = list
            .files
            .iter()
            .enumerate()
            .filter(|(_, f)| {
                if self.scope.is_some_and(|staged| staged != f.staged) {
                    return false;
                }
                if query.is_empty() {
                    return true;
                }
                let name = fold(&format!("{} {}", f.path, f.from.as_deref().unwrap_or("")));
                query.split_whitespace().all(|word| name.contains(word))
            })
            .map(|(i, _)| i)
            .collect();
    }
    fn filter_changed(&mut self, view: View) {
        self.files_scroll = 0.;
        self.notice = None;
        self.detail = false;
        self.refilter();
        if self.list.is_some() && self.current().is_none() {
            self.file = None;
            self.clear_diff();
            self.pending = None;
            self.problem = None;
            if !self.filtered.is_empty() {
                self.choose(view, 0, false);
            }
        }
    }
    fn choose(&mut self, view: View, at: usize, detail: bool) {
        let (Some(list), Some(&index)) = (&self.list, self.filtered.get(at)) else {
            return;
        };
        let file = &list.files[index];
        self.detail = detail;
        if detail {
            self.searching = false;
            self.filter.clear_composing();
        }
        if self.file.as_ref() == Some(file) && (self.diff.is_some() || self.pending.is_some()) {
            return;
        }
        let call = self.call.select(list, file);
        self.file = Some(file.clone());
        self.clear_diff();
        self.request(view, call);
    }
    fn prepare(&mut self, columns: usize) {
        if self.columns == columns {
            return;
        }
        let Some(d) = self.diff.as_ref() else { return };
        let line = self
            .rows
            .get(self.scroll.floor() as usize)
            .map_or(0, |row| row.line);
        self.columns = columns;
        self.rows = diff::wrap(&d.lines, columns);
        self.scroll = self.rows.partition_point(|row| row.line < line) as f64;
    }

    fn quote(&self) -> Result<String, &'static str> {
        self.snapshot().map(|n| n.quote)
    }
    fn activate(&mut self, view: View, action: Action) -> Outcome {
        use Action::*;
        if self.busy() && action != Close {
            return Outcome::Stay;
        }
        self.pressed = None;
        self.hovering = None;
        self.notice = None;
        if !matches!(action, Find | AllFiles | NextMatch | PrevMatch) {
            self.find.typing = false;
        }
        if matches!(
            action,
            History
                | Search
                | Clear
                | Files
                | Scope(_)
                | Refresh
                | File(_)
                | Stage
                | Comment
                | CommentAt(_)
                | Notes
                | Edit(_)
                | Draft
                | Line(_)
                | Extend(_)
                | Previous
                | Next
        ) {
            self.find.close()
        }
        match action {
            Close => return Outcome::Close,
            Files => {
                self.detail = false;
                self.searching = false;
                self.modal = Modal::None;
            }
            OpenFile => {
                if let Some(d) = &self.diff
                    && !self.call.historical()
                    && d.patch.file.status != 'D'
                {
                    let at = self
                        .selected
                        .or_else(|| d.hunks.first().copied())
                        .unwrap_or(0);
                    let line = d.lines.iter().skip(at).find_map(|l| l.new).unwrap_or(1);
                    return Outcome::File(d.patch.file.path.clone(), line.max(1) as usize);
                }
            }
            History => self.open_history(view),
            Current => self.change_source(view, None),
            Branches | Commits => {
                self.history.branches = action == Branches;
                self.history.clear_query();
            }
            Revision(i) => self.change_source(view, Some(i)),
            HistoryFilter => self.history.query.select_all(),
            ClearHistory => self.history.clear_query(),
            Refresh => self.refresh(view),
            Find => self.start_find(view),
            AllFiles => {
                self.find.all = !self.find.all || self.diff.is_none();
                self.find.typing = true;
                self.scan(view);
            }
            NextMatch | PrevMatch => self.step_hit(action == PrevMatch),
            EndFind => self.find.close(),
            Search => {
                self.detail = false;
                self.searching = true;
                self.filter.select_all();
            }
            Clear => {
                self.filter = TextField::new(String::new(), false);
                self.searching = true;
                self.filter_changed(view)
            }
            File(at) => self.choose(view, at, true),
            Scope(which) => {
                if self.scope != which {
                    self.scope = which;
                    self.filter_changed(view)
                }
            }
            Line(i) if self.span() == Some((i, i)) => {
                self.selected = None;
                self.anchor = None;
            }
            Line(i) => self.select(i, false),
            Extend(i) => self.select(i, true),
            Comment => self.edit(None),
            CommentAt(i) => {
                self.select(i, false);
                self.edit(None)
            }
            Notes => {
                self.modal = Modal::Notes;
                self.searching = false;
            }
            Save if self.modal == Modal::Edit => self.save_note(),
            Edit(i) => self.edit(Some(i)),
            Remove(i) if self.modal == Modal::Notes => self.remove_note(i),
            Undo => self.undo_remove(),
            Previous | Next => {
                if let Some(d) = &self.diff
                    && !d.hunks.is_empty()
                {
                    let here = self
                        .rows
                        .get(self.scroll.floor() as usize)
                        .map_or(0, |r| r.line);
                    let index = self.selected.unwrap_or(here);
                    let h = if action == Next {
                        d.hunks
                            .iter()
                            .copied()
                            .find(|&i| i > index)
                            .unwrap_or(d.hunks[0])
                    } else {
                        d.hunks
                            .iter()
                            .copied()
                            .rev()
                            .find(|&i| i < index)
                            .unwrap_or(*d.hunks.last().unwrap())
                    };
                    self.scroll = self.rows.partition_point(|r| r.line < h) as f64;
                    self.select(h, false);
                    self.searching = false;
                }
            }
            Copy => {
                if let Some(d) = &self.diff {
                    let text = if self.selected.is_some() {
                        self.quote().ok()
                    } else {
                        Some(d.patch.text.clone())
                    };
                    self.notice = Some(
                        if text
                            .as_deref()
                            .is_some_and(|s| view.set_pasteboard_text(s).is_ok())
                        {
                            if self.selected.is_some() {
                                "Selection copied"
                            } else {
                                "Patch copied"
                            }
                        } else {
                            "Could not copy"
                        }
                        .into(),
                    );
                }
            }
            Stage if self.diff.is_some() && !self.call.historical() => {
                self.modal = Modal::Confirm;
                self.searching = false;
            }
            Cancel if self.modal == Modal::Edit => self.end_edit(),
            Cancel if self.modal == Modal::History => {
                self.modal = Modal::None;
                self.history.pending = None;
            }
            Cancel if self.modal == Modal::Agent && self.from_notes => self.modal = Modal::Notes,
            Cancel => self.modal = Modal::None,
            Confirm if self.modal == Modal::Confirm && !self.call.historical() => {
                self.modal = Modal::None;
                if let (Some(d), Some(list)) = (&self.diff, &self.list) {
                    self.request(
                        view,
                        self.call
                            .select(list, &d.patch.file)
                            .confirm(d.patch.digest),
                    );
                }
            }
            Draft => {
                if let Err(e) = self.draft() {
                    self.notice = Some(e.to_string())
                } else {
                    self.agents = Provider::choices(self.connection.programs());
                    self.agent = 0;
                    self.searching = false;
                    self.from_notes = self.modal == Modal::Notes;
                    self.modal = Modal::Agent;
                }
            }
            Agent(at) if self.modal == Modal::Agent => {
                if let (Some(provider), Ok(quote)) = (self.agents.get(at), self.draft()) {
                    return Outcome::Draft(provider.clone(), format!("{quote}\n"));
                }
            }
            Earlier => self.agent = self.agent.saturating_sub(1),
            Later => self.agent = (self.agent + 1).min(self.agents.len().saturating_sub(1)),
            _ => {}
        }
        Outcome::Stay
    }
}

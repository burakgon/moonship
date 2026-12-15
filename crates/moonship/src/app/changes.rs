//! Git review stays attached to its opening terminal, including when
//! another computer has a terminal with the same number.
mod diff;
mod find;
mod history;
mod input;
mod layout;
mod notes;
mod publication;
mod rows;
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

#[derive(Clone, Copy)]
pub struct Surface {
    pub main: super::sidebar::Rect,
    pub inspector: Option<super::sidebar::Rect>,
}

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
    Split,
    Unified,
    InlineNote(usize),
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
    Commit,
    Push,
    Message,
    Proceed,
    Recheck,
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
    Publish,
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
    pub tab: u64,
    pub tab_close: Option<super::sidebar::Rect>,
    resume_at: Option<Bookmark>,
    pub id: u32,
    pub folder: String,
    pub connection: Connection,
    call: Call,
    observed_branch: Option<String>,
    history: history::History,
    list: Option<List>,
    filtered: Vec<usize>,
    filter: TextField,
    find: find::Find,
    pending: Option<Pending>,
    diff: Option<Arc<Diff>>,
    file: Option<File>,
    requested_path:Option<String>,
    selected: Option<usize>,
    anchor: Option<usize>,
    dragging: bool,
    scope: Option<bool>,
    review: notes::Review,
    from_notes: bool,
    rows: Vec<Row>,
    display: rows::Display,
    side_by_side: bool,
    columns: usize,
    scroll: f64,
    files_scroll: f64,
    modal: Modal,
    publication: Option<Box<publication::Publication>>,
    commit_draft: String,
    pub changed: bool,
    agents: Vec<Provider>,
    agent: usize,
    hovering: Option<Action>,
    pressed: Option<Action>,
    searching: bool,
    detail: bool,
    problem: Option<&'static str>,
    notice: Option<String>,
}

struct Bookmark {
    digest: [u8; 32],
    line: usize,
    selected: Option<usize>,
    anchor: Option<usize>,
}

impl Changes {
    pub fn open(view: View, id: u32, folder: String, connection: Connection) -> Self {
        let mut ui = Self::new(id, folder, connection);
        ui.refresh(view);
        ui
    }
    fn new(id: u32, folder: String, connection: Connection) -> Self {
        Self {
            tab: super::files::next_tab(),
            tab_close: None,
            resume_at: None,
            id,
            call: Call::list(id, &folder),
            observed_branch: None,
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
            requested_path:None,
            selected: None,
            anchor: None,
            dragging: false,
            scope: None,
            review: notes::Review::default(),
            from_notes: false,
            rows: vec![],
            display: rows::Display::default(),
            side_by_side: false,
            columns: 0,
            scroll: 0.,
            files_scroll: 0.,
            modal: Modal::None,
            publication: None,
            commit_draft: String::new(),
            changed: false,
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

    pub fn focus_path(&mut self, view:View, path:String) {
        if self.call.historical(){ self.change_source(view,None); }
        self.resume_at=None;
        self.scope=None;
        self.filter=TextField::default();
        self.requested_path=Some(path);
    }

    fn busy(&self) -> bool {
        self.pending.as_ref().is_some_and(|p| p.call.applying()) || self.writing()
    }

    pub fn can_switch(&self) -> bool {
        !self.busy() && self.modal == Modal::None && !self.dragging && self.pressed.is_none()
    }

    /// Keep filters, the selected file and notes. Drop the file listing,
    /// rendered diff, search results and workers when another tab is active.
    /// Never restore a line selection over a different version of a patch.
    pub fn shelve(&mut self) {
        if let Some(d) = &self.diff {
            self.resume_at = Some(Bookmark {
                digest: d.patch.digest,
                line: self.top_line(),
                selected:self.selected,
                anchor:self.anchor,
            });
        }
        self.pending = None;
        self.find.close();
        self.list = None;
        self.filtered = Vec::new();
        self.clear_diff();
        self.rows = Vec::new();
        self.filter.clear_composing();
        self.searching = false;
        self.hovering = None;
        self.notice = None;
        self.history.shelve();
        self.tab_close = None;
    }

    /// Whether it has to read its files again before it shows them.
    pub fn shelved(&self) -> bool {
        self.list.is_none()
    }

    pub fn revisit(&mut self,view: View,branch:Option<&str>) {
        self.observed_branch = branch.map(str::to_owned);
        self.refresh(view);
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

    /// Refresh the working diff when a checkout switches branches. Leave
    /// historical comparisons and pending notes alone. Close a staging
    /// confirmation that no longer refers to the visible branch.
    pub fn follow_branch(&mut self, view: View, branch: Option<&str>) {
        let Some(branch) = branch else { return };
        if self.observed_branch.as_deref() == Some(branch) || !matches!(self.modal, Modal::None | Modal::Confirm) {
            return;
        }
        if self.observed_branch.replace(branch.into()).is_some() && !self.call.historical() {
            self.refresh(view);
        }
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
        self.display=rows::Display::default();
        self.scroll = 0.;
        self.columns = 0;
    }

    pub fn wake(&mut self, view: View) {
        self.poll_publication(view);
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
                if let Some(path)=self.requested_path.take() {
                    self.file=list.files.iter().find(|f|f.path==path).cloned();
                    if self.file.is_none() {
                        self.filter=TextField::new(path,false);
                        self.notice=Some("This file has no current changes.".to_owned());
                    }
                }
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
                    if let Some(at) = &self.resume_at {
                        if at.digest == d.patch.digest {
                            self.anchor = at.anchor;
                            self.selected = at.selected;
                        } else {
                            self.resume_at = None;
                        }
                    }
                    self.diff = Some(Arc::new(d));
                    if self.find.open {
                        self.scan(view);
                    }
                } else {
                    self.problem = Some("The file list changed. Refresh to review it again.")
                }
            }
            Ok(Page::Updated) => {
                self.changed = true;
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
            Commit | Push if self.modal == Modal::None && !self.call.historical() => self.start_publication(view, action == Push),
            Proceed if self.modal == Modal::Publish => self.send_publication(view, true),
            Recheck if self.modal == Modal::Publish => self.send_publication(view, false),
            Cancel if self.modal == Modal::Publish => self.cancel_publication(view),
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
            Edit(i) | InlineNote(i) => self.edit(Some(i)),
            Split | Unified => self.side_by_side = action == Split,
            Remove(i) if self.modal == Modal::Notes => self.remove_note(i),
            Undo => self.undo_remove(),
            Previous | Next => {
                if let Some(d) = &self.diff
                    && !d.hunks.is_empty()
                {
                    let here = self.top_line();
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
                    self.scroll = self.row_for_line(h) as f64;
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
                    self.modal = Modal::None;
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

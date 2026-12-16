use super::{Action, Answer, Call, Changes, Modal, TextField, View, fold, mpsc, review};
use crate::review::{Catalog, Revision};
use desktop::window::Key;
type Incoming = mpsc::Receiver<Result<Catalog, &'static str>>;

pub(super) struct History {
    pub pending: Option<Incoming>,
    menu: Catalog,
    pub branches: bool,
    pub query: TextField,
    pub filtered: Vec<usize>,
    pub at: usize,
    pub trouble: Option<&'static str>,
    pub current: Option<Revision>,
    pub comparing: bool,
    pub scroll: f64,
}
impl Default for History {
    fn default() -> Self {
        Self {
            pending: None,
            menu: Catalog::default(),
            branches: false,
            query: TextField::new(String::new(), false),
            filtered: vec![],
            at: 0,
            trouble: None,
            current: None,
            comparing: false,
            scroll: 0.,
        }
    }
}
impl History {
    pub fn shelve(&mut self) {
        self.menu = Catalog::default();
        self.filtered = Vec::new();
        self.pending = None;
    }

    pub fn rows(&self) -> usize {
        self.menu.commits.len().max(self.menu.branches.len())
    }
    pub fn items(&self) -> &[Revision] {
        if self.branches {
            &self.menu.branches
        } else {
            &self.menu.commits
        }
    }
    pub fn clear_query(&mut self) {
        self.query = TextField::new(String::new(), false);
        self.filter()
    }
    pub fn filter(&mut self) {
        self.at = 0;
        self.scroll = 0.;
        let q = fold(&self.query.value);
        self.filtered = self
            .items()
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                if q.is_empty() {
                    return true;
                }
                let row = fold(&format!("{} {} {}", r.short, r.name, r.detail));
                q.split_whitespace().all(|word| row.contains(word))
            })
            .map(|(i, _)| i)
            .collect();
    }
    pub fn insert(&mut self, s: &str, paste: bool) {
        self.query.clear_composing();
        if self.query.insert(s, paste) {
            self.filter();
        }
    }
    pub fn key(&mut self, view: View, k: &Key, page: usize) -> Option<Action> {
        use Action::*;
        if k.composing {
            self.insert(&k.text, false);
            return None;
        }
        match k.code {
            0x35 => {
                return Some(if self.query.value.is_empty() {
                    Cancel
                } else {
                    ClearHistory
                });
            }
            0x30 => return Some(if self.branches { Commits } else { Branches }),
            0x24 | 0x4c if !k.repeat => {
                return self
                    .filtered
                    .get(self.at)
                    .map(|_| Action::Revision(self.at));
            }
            0x7e | 0x7d | 0x74 | 0x79 => {
                let step = if matches!(k.code, 0x74 | 0x79) {
                    page as isize
                } else {
                    1
                };
                self.step(
                    if matches!(k.code, 0x7e | 0x74) {
                        -step
                    } else {
                        step
                    },
                    page,
                );
            }
            _ if self.query.edit_key(view, k) => self.filter(),
            _ => {}
        }
        None
    }
    fn step(&mut self, delta: isize, page: usize) {
        self.at = self
            .at
            .saturating_add_signed(delta)
            .min(self.filtered.len().saturating_sub(1));
        self.scroll = self
            .scroll
            .clamp((self.at + 1).saturating_sub(page) as f64, self.at as f64);
    }
}
impl Changes {
    pub(super) fn open_history(&mut self, view: View) {
        self.modal = Modal::History;
        self.searching = false;
        self.history.menu = Catalog::default();
        self.history.clear_query();
        self.history.trouble = None;
        let (tx, rx) = mpsc::channel();
        let call = self.call.catalog();
        let conn = self.connection.clone();
        let wake = view.waker();
        self.history.pending = Some(rx);
        if std::thread::Builder::new()
            .name("history".into())
            .spawn(move || {
                let get = || {
                    if conn.stale() || conn.retired() {
                        return Err("Computer unavailable.");
                    }
                    let stream = conn
                        .stream(false)
                        .map_err(|_| "Could not open this computer.")?;
                    let Answer::Catalog(catalog) = review::run(stream, conn.remote(), call)? else {
                        return Err("Could not read history.");
                    };
                    Ok(catalog)
                };
                if tx.send(get()).is_ok() {
                    wake.wake()
                }
            })
            .is_err()
        {
            self.history.trouble = Some("Could not open history.");
            self.history.pending = None;
        }
    }
    pub(super) fn poll_history(&mut self, view: View) {
        let Some(rx) = &self.history.pending else {
            return;
        };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Err("Connection lost. Reopen History."),
        };
        self.history.pending = None;
        match result {
            Ok(catalog) => {
                self.history.menu = catalog;
                self.history.filter();
            }
            Err(e) => self.history.trouble = Some(e),
        }
        view.request_frame();
    }
    pub(super) fn change_source(&mut self, view: View, position: Option<usize>) {
        let current = if let Some(p) = position {
            let Some(&n) = self.history.filtered.get(p) else {
                return;
            };
            Some(self.history.items()[n].clone())
        } else {
            None
        };
        let branches = self.history.branches;
        self.compare_with(view, current, branches);
    }
    pub(super) fn compare(&mut self, view: View, key: [u8; 32], name: &str) {
        self.compare_with(view, Some(Revision { key, name: name.into(), detail: String::new(), short: String::new() }), false);
    }
    fn compare_with(&mut self, view: View, current: Option<Revision>, branches: bool) {
        let fresh = Call::list(self.id, &self.folder);
        self.call = current.as_ref().map_or(fresh, |r| fresh.compare(r.key));
        self.history.current = current;
        self.history.comparing = self.history.current.is_some() && branches;
        self.history.pending = None;
        self.file = None;
        self.scope = None;
        self.filter = TextField::new(String::new(), false);
        self.files_scroll = 0.;
        self.detail = false;
        self.searching = false;
        self.refresh(view);
    }
}

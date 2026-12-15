//! Confirmation UI for the staged snapshot and a single upstream branch.
//! The UI never queues a retry. Every write consumes its preview.
use super::{Changes, Connection, Modal, Outcome, layout::Geometry};
use crate::{
    app::{menus::Command, multiline::Editor, theme::Theme},
    review::{record, ship},
};
use desktop::window::{Event, KeyKind, View};
use std::sync::mpsc;

pub(super) enum Preview {
    Commit(record::Preview),
    Push(Box<ship::Push>),
}
enum Task {
    Preview,
    Commit([u8; 32], String),
    Push(Box<ship::Push>),
}
enum Response {
    Ready(Preview),
    Done(String),
}
type Reply = Result<Response, String>;

#[derive(Default)]
struct Work {
    receiver: Option<mpsc::Receiver<Reply>>,
    writing: bool,
}
pub(super) struct Publication {
    pub push: bool,
    pub body: Editor,
    pub preview: Option<Preview>,
    pub problem: Option<String>,
    pub offset: f64,
    pub overflow: bool,
    pub rows: std::cell::RefCell<(usize, Vec<String>)>,
    work: Work,
}

struct Target {
    connection: Connection,
    call: record::Call,
    push: bool,
    root: String,
}

impl Target {
    fn run(self, task: Task) -> Reply {
        if self.connection.stale() || self.connection.retired() {
            return Err("Computer disconnected. Check your connection and reopen Changes.".into());
        }
        let stream = self
            .connection
            .stream(false)
            .map_err(|_| "Computer unavailable. Reconnect and review again.")?;
        let remote = self.connection.remote();
        if self.push {
            if remote || record::checkout(stream, &self.call).map_err(|e| e.message)? != self.root {
                return Err("The Git folder changed. Reopen Changes on this computer.".into());
            }
            return match task {
                Task::Preview => Ok(Response::Ready(Preview::Push(Box::new(ship::push_preview(
                    &self.root,
                )?)))),
                Task::Push(plan) => Ok(Response::Done(ship::push(*plan)?)),
                _ => Err("Check the branch and review the destination again.".into()),
            };
        }
        let call = match task {
            Task::Commit(token, message) => self.call.confirm(token, message),
            Task::Preview => self.call,
            _ => return Err("Review the staged files again.".into()),
        };
        Ok(match record::run(stream, remote, call).map_err(|e| e.message)? {
            record::Answer::Ready(data) => Response::Ready(Preview::Commit(data)),
            record::Answer::Committed(summary) => Response::Done(summary),
        })
    }
}

impl Publication {
    pub fn writing(&self) -> bool {
        self.work.writing
    }
    pub fn ready(&self) -> bool {
        self.preview.is_some()
            && (self.push || {
                let field = &self.body.field;
                field.composing.is_empty()
                    && !self.overflow
                    && field.value.len() <= record::MESSAGE_LIMIT
                    && !field.value.trim().is_empty()
                    && !field.value.contains('\0')
            })
    }
    pub fn warning(&self) -> bool {
        self.overflow || self.body.field.value.len() > record::MESSAGE_LIMIT || self.body.field.value.contains('\0')
    }
}

impl Changes {
    pub fn writing(&self) -> bool {
        self.publication.as_ref().is_some_and(|p| p.writing())
    }
    pub(super) fn start_publication(&mut self, view: View, push: bool) {
        let Some(list) = self.list.as_ref() else { return };
        if push && self.connection.remote() || !push && !list.files.iter().any(|f| f.staged) {
            return;
        }
        self.searching = false;
        self.find.close();
        self.modal = Modal::Publish;
        self.publication = Some(Box::new(Publication {
            push,
            body: Editor::new(if push {
                String::new()
            } else {
                std::mem::take(&mut self.commit_draft)
            }),
            preview: None,
            problem: None,
            offset: 0.,
            overflow: false,
            rows: Default::default(),
            work: Work::default(),
        }));
        self.send_publication(view, false)
    }
    pub(super) fn send_publication(&mut self, view: View, confirm: bool) {
        let (Some(p), Some(list)) = (&mut self.publication, &self.list) else {
            return;
        };
        if p.work.receiver.is_some() || confirm && !p.ready() {
            return;
        }
        let task = if confirm {
            match p.preview.take() {
                Some(Preview::Commit(plan)) => Task::Commit(plan.token, p.body.field.value.trim().to_owned()),
                Some(Preview::Push(plan)) => Task::Push(plan),
                None => return,
            }
        } else {
            Task::Preview
        };
        let target = Target {
            connection: self.connection.clone(),
            call: record::Call::preview(self.id, &self.folder),
            push: p.push,
            root: list.root.clone(),
        };
        let wake = view.waker();
        let (tx, rx) = mpsc::channel();
        p.problem = None;
        p.rows.get_mut().0 = 0;
        p.preview = None;
        p.offset = 0.;
        p.work = Work {
            receiver: Some(rx),
            writing: confirm,
        };
        if std::thread::Builder::new()
            .name("review-git".into())
            .spawn(move || {
                if tx.send(target.run(task)).is_ok() {
                    wake.wake()
                }
            })
            .is_err()
        {
            p.work = Work::default();
            p.problem = Some("Could not start Git. Try again.".into());
        }
        view.request_frame()
    }
    pub(super) fn poll_publication(&mut self, view: View) {
        let Some(p) = &mut self.publication else { return };
        let Some(rx) = &p.work.receiver else { return };
        let result = match rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Err("Lost the response. Verify Git history before trying again.".into()),
            Ok(reply) => reply,
        };
        self.pressed = None;
        self.hovering = None;
        self.changed |= p.writing();
        p.work = Work::default();
        p.rows.get_mut().0 = 0;
        match result {
            Ok(Response::Ready(preview)) => p.preview = Some(preview),
            Ok(Response::Done(detail)) => {
                self.publication = None;
                self.notice = Some(detail);
                self.detail = false;
                self.scope = None;
                self.refresh(view);
            }
            Err(message) => p.problem = Some(message),
        }
        view.request_frame()
    }
    pub(super) fn cancel_publication(&mut self, view: View) {
        if self.writing() {
            return;
        }
        let Some(p) = self.publication.take() else { return };
        if !p.push {
            self.commit_draft = p.body.field.value;
        }
        self.modal = Modal::None;
        self.pressed = None;
        self.hovering = None;
        if p.problem.is_some() {
            self.refresh(view)
        }
        view.request_frame()
    }
    pub(super) fn publication_input(&mut self, view: View, event: &Event, g: Geometry, theme: &Theme) -> Outcome {
        let Some(p) = &mut self.publication else {
            return Outcome::Stay;
        };
        if p.writing() {
            return Outcome::Stay;
        }
        let layout = g.publication(p);
        let field = layout.body;
        let editing = matches!(p.preview, Some(Preview::Commit(_)));
        match event {
            Event::Key(k) if k.kind == Some(KeyKind::Down) && !k.composing && k.code == 0x35 => {
                self.cancel_publication(view)
            }
            Event::Command(n) if matches!(Command::numbered(*n), Some(Command::CloseTerminal | Command::Review)) => {
                self.cancel_publication(view)
            }
            Event::Key(k) if editing && k.kind == Some(KeyKind::Down) => {
                p.overflow = if !k.composing && matches!(k.code, 0x24 | 0x4c) {
                    !p.body.insert("\n")
                } else {
                    !p.body.key(view, k, field, g.scale)
                };
            }
            Event::Text(t) | Event::Paste(t) if editing => p.overflow = !p.body.insert(t),
            Event::Marked { text, selected } if editing => {
                p.body.field.composing = text.clone();
                p.body.field.composing_cursor = *selected;
            }
            Event::Command(n) if editing && Command::numbered(*n) == Some(Command::SelectAll) => p.body.select_all(),
            Event::Copy if editing => {
                if let Some(text) = p.body.field.selected_text() {
                    let _ = view.set_pasteboard_text(text);
                }
            }
            Event::Scroll(s) if editing && field.contains(s.x, s.y) => p.body.scroll(s.dy, s.precise, field, g.scale),
            Event::Scroll(s) if layout.list.contains(s.x, s.y) => {
                let dy = if s.precise {
                    s.dy / layout.line as f64
                } else {
                    s.dy * 2.
                };
                p.offset = (p.offset - dy).clamp(0., layout.limit as f64)
            }
            Event::Mouse(m) if !editing || !p.body.mouse(m, field, g.scale) => return self.pointer(view, m, g, theme),
            _ => return Outcome::Stay,
        }
        view.request_frame();
        Outcome::Stay
    }
}

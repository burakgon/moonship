//! What is dropped on a Terminal is written as Ghostty writes it: a file by
//! its path, escaped for a shell. In a Terminal of another computer the
//! files go over first and their paths there are written, with one quiet
//! line in the Pane while they go; a picture pasted there goes so too.
use super::*;
use crate::app::card;
use std::fmt::Write as _;
use std::sync::atomic::AtomicU64;

/// Files going over for a Terminal: how far, and then what to write in it
/// or why nothing.
pub(super) struct Sending {
    terminal: u32,
    count: usize,
    went: Arc<[AtomicU64; 2]>,
    answer: mpsc::Receiver<Result<String, String>>,
}

#[derive(Default)]
pub(super) struct Dropping {
    sending: Vec<Sending>,
}

impl Viewer {
    /// Writes what was dropped into the Pane at `target`; on another
    /// computer that takes files, once they are there.
    pub(super) fn drop_into(&mut self, view: View, target: usize, items: Vec<Dropped>) {
        let files: Vec<String> = items.iter().filter_map(|item| if let Dropped::File(path) = item { Some(path.clone()) } else { None }).collect();
        let over = self.connection.remote() && !files.is_empty() && self.bar.as_ref().is_some_and(|bar| bar.projects.uploads);
        if !over {
            let text: Vec<String> = items.into_iter().map(|item| match item {
                Dropped::File(path) => shell_escaped(&path),
                Dropped::Text(text) => text,
            }).collect();
            self.terminal_paste(view, target, text.join(" "));
            return;
        }
        let Some(pane) = self.panes.get(target) else { return };
        let (terminal, count) = (pane.id, files.len());
        let (tx, rx) = mpsc::channel();
        let went: Arc<[AtomicU64; 2]> = Arc::default();
        let (connection, waker, told) = (self.connection.clone(), view.waker(), went.clone());
        let sent = std::thread::Builder::new().name("dropped-files".into()).spawn(move || {
            let tell = |sent: u64, all: u64| {
                told[0].store(sent, Ordering::Relaxed);
                told[1].store(all, Ordering::Relaxed);
                waker.wake();
            };
            let answer = crate::app::sending::over(&connection, &files, &tell).map(|there| {
                let mut there = there.into_iter();
                let text: Vec<String> = items.into_iter().map(|item| match item {
                    Dropped::File(_) => there.next().map(|path| shell_escaped(&path)).unwrap_or_default(),
                    Dropped::Text(text) => text,
                }).collect();
                text.join(" ")
            });
            if tx.send(answer).is_ok() {
                waker.wake();
            }
        });
        if sent.is_ok() {
            self.dropping.sending.push(Sending { terminal, count, went, answer: rx });
        }
        view.request_frame();
    }

    /// A picture pasted with no text: on another computer it goes over and
    /// its path there is written, as a dropped one's. Here a program reads
    /// the pasteboard itself.
    pub(super) fn paste_picture_into(&mut self, view: View, path: String) {
        if self.connection.remote() && self.bar.as_ref().is_some_and(|bar| bar.projects.uploads) {
            self.drop_into(view, self.focused, vec![Dropped::File(path)]);
        }
    }

    /// Writes what came over in its Terminal, if that is still open, or
    /// says why nothing came.
    pub(super) fn tend_drops(&mut self, view: View) {
        let mut done = vec![];
        self.dropping.sending.retain(|sending| match sending.answer.try_recv() {
            Err(mpsc::TryRecvError::Empty) => true,
            Ok(answer) => {
                done.push((sending.terminal, answer));
                false
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                done.push((sending.terminal, Err("The files did not go.".into())));
                false
            }
        });
        for (terminal, answer) in done {
            match answer {
                Ok(text) => {
                    if let Some(index) = self.panes.iter().position(|pane| pane.id == terminal) {
                        self.terminal_paste(view, index, text);
                    }
                }
                Err(why) => {
                    if let Some(bar) = &mut self.bar {
                        bar.word = Some(why);
                    }
                }
            }
            view.request_frame();
        }
    }

    /// What one quiet line in a Pane says while its files go over.
    fn sending_words(&self, sending: &Sending) -> String {
        let (sent, all) = (sending.went[0].load(Ordering::Relaxed), sending.went[1].load(Ordering::Relaxed));
        let what = if sending.count == 1 { "a file".to_owned() } else { format!("{} files", sending.count) };
        format!("Sending {what} to {}… {} %", self.connection.name(), (sent * 100).checked_div(all).unwrap_or(0))
    }

    /// The line, at the foot of its Pane.
    pub(super) fn draw_drops(&self, marks: &mut Vec<Mark<'_>>) {
        let scale = self.glyphs.scale;
        let px = |v: f64| (v * scale).round() as i32;
        for sending in &self.dropping.sending {
            let Some(pane) = self.panes.iter().find(|pane| pane.id == sending.terminal) else { continue };
            let words = self.sending_words(sending);
            let width = px(Style::Message.wide(&words) + 28.).min(pane.room.0 as i32);
            let r = Rect { x: pane.at.0 as i32 + (pane.room.0 as i32 - width) / 2, y: pane.at.1 as i32 + pane.room.1 as i32 - px(40.), width, height: px(28.) };
            let mut p = card::Paint { marks, scale };
            card::small(r, 14., scale, &self.theme, p.marks);
            p.text(r, &words, Style::Message, Align::Center, self.theme.chrome.secondary);
        }
    }

    /// The lines, as the scene tells them.
    pub(super) fn describe_drops(&self, out: &mut String) {
        for sending in &self.dropping.sending {
            let _ = writeln!(out, "pane-sending {} {}", sending.terminal, self.sending_words(sending));
        }
    }
}

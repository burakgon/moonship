//! What is dropped on a Terminal is written as Ghostty writes it: a file by
//! its path, escaped for a shell. In a Terminal of another computer the
//! files go over first and their paths there are written, with one quiet
//! line in the Pane while they go. A picture that is pasted, and files
//! copied in the Finder, are written so too.
use super::*;
use crate::app::card;
use crate::app::sidebar::Goes;
use std::fmt::Write as _;
use std::sync::atomic::AtomicU64;

/// Files going over for a Terminal: how far, and then what to write in it
/// or why nothing.
pub(super) struct Sending {
    /// Its computer: the same number names another Terminal elsewhere.
    connection: Connection,
    terminal: u32,
    count: usize,
    went: Arc<[AtomicU64; 2]>,
    answer: mpsc::Receiver<Result<String, String>>,
    /// What to write, when it came while its Terminal was not in view.
    there: Option<String>,
}

#[derive(Default)]
pub(super) struct Dropping {
    sending: Vec<Sending>,
}

impl Dropping {
    /// Takes out what is on its way to Terminals that go to another window:
    /// it is written there.
    pub(super) fn part(&mut self, route: &Connection, goes: &Goes) -> Dropping {
        Dropping { sending: self.sending.extract_if(.., |one| one.connection.same(route) && goes.has(one.terminal)).collect() }
    }

    pub(super) fn join(&mut self, part: Dropping) {
        let Dropping { sending } = part;
        self.sending.extend(sending);
    }
}

impl Viewer {
    /// Writes what was dropped into the Pane at `target`; on another
    /// computer that takes files, once they are there.
    pub(super) fn drop_into(&mut self, view: View, target: usize, items: Vec<Dropped>) {
        if self.sleeps_through(view, target) {
            return;
        }
        let files: Vec<String> = items.iter().filter_map(|item| if let Dropped::File(path) = item { Some(path.clone()) } else { None }).collect();
        let over = self.connection.remote() && !files.is_empty() && self.bar.as_ref().is_some_and(|bar| bar.projects.takes_files());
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
            let answer = match crate::app::sending::over(&connection, &files, &tell) {
                // One not heard of yet that turns out to take none: as there.
                Err(why) if why == crate::projects::UNKNOWN => Ok(files),
                answer => answer,
            };
            let answer = answer.map(|there| {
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
            self.dropping.sending.push(Sending { connection: self.connection.clone(), terminal, count, went, answer: rx, there: None });
        }
        view.request_frame();
    }

    /// Whether what is pasted now is for the Terminal or the chat in view:
    /// no card, no document and no field of the window has the keys.
    pub(super) fn pastes_below(&self) -> bool {
        let covered = self.has_dialog() && !self.for_terminal(&Event::Paste(String::new()));
        let finding = self.panes.get(self.focused).is_some_and(|pane| pane.finding().is_some());
        !covered && !finding && !self.shipping.typing() && !self.seeks_in_tree() && !self.pull_has_keys()
    }

    /// Ctrl+V in an agent on another computer is Paste. The agent would look
    /// at the clipboard over there, which has nothing of this person's.
    pub(super) fn pastes_from_here(&mut self, view: View, key: &native::Key) -> bool {
        let held = key.modifiers & (modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION | modifiers::SHIFT);
        let paste = held == modifiers::CONTROL && !key.composing && key.base.eq_ignore_ascii_case("v") && matches!(key.kind, Some(KeyKind::Down | KeyKind::Up));
        let agent = |pane: &Pane| !pane.talk && self.bar.as_ref().is_some_and(|bar| bar.agent_in(pane.id).is_some());
        if !paste || !self.connection.remote() || !self.panes.get(self.focused).is_some_and(agent) {
            return false;
        }
        if key.kind == Some(KeyKind::Down) && !key.repeat {
            view.read_paste();
        }
        true
    }

    /// A picture pasted with no text: it lies in a file now, whose path is
    /// written as a dropped one's. Not in a Terminal of a computer that
    /// takes no files: that could not read it.
    pub(super) fn paste_picture_into(&mut self, view: View, path: String) {
        if !self.connection.remote() || self.bar.as_ref().is_some_and(|bar| bar.projects.takes_files()) {
            self.drop_into(view, self.focused, vec![Dropped::File(path)]);
        }
    }

    /// Writes what came over in its Terminal, once that is in view, or says
    /// why nothing came.
    pub(super) fn tend_drops(&mut self, view: View) {
        if self.dropping.sending.is_empty() {
            return;
        }
        let mut done = vec![];
        let (connection, panes) = (&self.connection, &self.panes);
        self.dropping.sending.retain_mut(|sending| {
            let answer = match sending.there.take() {
                Some(text) => Ok(text),
                None => match sending.answer.try_recv() {
                    Err(mpsc::TryRecvError::Empty) => return true,
                    Err(mpsc::TryRecvError::Disconnected) => Err("The files did not go.".into()),
                    Ok(answer) => answer,
                },
            };
            let in_view = connection.same(&sending.connection) && panes.iter().any(|pane| pane.id == sending.terminal && lock(&pane.live).accepting().is_some());
            match answer {
                Ok(text) if !in_view => {
                    sending.there = Some(text);
                    !sending.connection.retired()
                }
                answer => {
                    done.push((sending.terminal, answer));
                    false
                }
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

    /// Those on their way to the computer in view.
    fn going(&self) -> impl Iterator<Item = &Sending> {
        self.dropping.sending.iter().filter(|sending| sending.there.is_none() && self.connection.same(&sending.connection))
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
        for sending in self.going() {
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
        for sending in self.going() {
            let _ = writeln!(out, "pane-sending {} {}", sending.terminal, self.sending_words(sending));
        }
    }
}

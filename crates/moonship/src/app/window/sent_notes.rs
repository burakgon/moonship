//! The notes an agent was just given: said at the foot of what is in front
//! for a few seconds, with Undo, which makes every note the message took
//! wait to be sent again. They are marked sent only once the words are in
//! the agent's prompt or its chat's field; words cancelled, refused or gone
//! elsewhere leave them waiting.
use super::*;
use crate::app::card::Paint;
use std::cell::Cell;
use std::path::PathBuf;

/// How long it is said, from when it is first in sight.
const SHOWN: Duration = Duration::from_secs(6);

pub(super) struct Sent {
    places: Vec<PathBuf>,
    diff: Vec<crate::app::changes::Origin>,
    count: usize,
    since: Cell<Option<Instant>>,
    waker: desktop::window::Waker,
}

impl Sent {
    /// It is said in another window now, for the time it has left.
    pub(super) fn moved(self, view: View) -> Sent {
        if let Some(since) = self.since.get() {
            view.waker().wake_after(SHOWN.saturating_sub(since.elapsed()) + Duration::from_millis(20));
        }
        Sent { waker: view.waker(), ..self }
    }

    fn words(&self) -> String {
        // In the chat's field or at the agent's prompt, for the person to
        // read and send: nothing is sent yet.
        if self.count == 1 { "1 note added to the message".to_owned() } else { format!("{} notes added to the message", self.count) }
    }

    /// Whether it is said no longer.
    fn over(&self) -> bool {
        self.since.get().is_some_and(|since| since.elapsed() >= SHOWN)
    }
}

impl Viewer {
    /// Words for an Agent are in its prompt or its field: the notes they
    /// held are marked sent now, and only those that were in them; they
    /// stay on their lines until they are resolved. Said, with Undo.
    pub(super) fn handed(&mut self, view: View, given: handing::Given) {
        let count: usize = given.files.iter().map(crate::app::line_notes::given).sum();
        for origin in &given.diff {
            self.words_given(origin);
        }
        if count > 0 {
            let places = given.files.into_iter().map(|message| message.place).collect();
            self.sent_notes = Some(Sent { places, diff: given.diff, count, since: Cell::new(None), waker: view.waker() });
        }
        self.notes_marked(view);
    }

    /// Notes were marked sent, or wait again: every window that shows them
    /// says so, also the one they were written in.
    fn notes_marked(&mut self, view: View) {
        if let Some(f) = self.files.as_deref_mut() {
            f.notes_changed();
        }
        view.request_frame();
        windows::tell_others(view, || {
            windows::Word::Do(Box::new(|other, view| {
                if let Some(f) = other.files.as_deref_mut() {
                    f.notes_changed();
                }
                view.request_frame();
            }))
        });
    }

    /// The card and its Undo, while it is said.
    fn sent_area(&self) -> Option<(Rect, Rect, String)> {
        let sent = self.sent_notes.as_ref().filter(|s| !s.over())?;
        // The card of a Terminal opening is in the same place: its time
        // begins once it is in sight.
        if self.opening_told() {
            return None;
        }
        if sent.since.get().is_none() {
            sent.since.set(Some(Instant::now()));
            sent.waker.wake_after(SHOWN + Duration::from_millis(20));
        }
        let px = |n: f64| (self.glyphs.scale * n).round() as i32;
        let words = sent.words();
        // The window's toast, its Undo at its end.
        let toast = crate::app::look::Toast { icon: None, words: &words, action: Some("Undo") };
        let main = self.main_workspace();
        let width = crate::app::look::toast_wide(&toast, self.glyphs.scale).min(main.width - px(24.)).max(0);
        let height = px(38.);
        // At the top of the middle, under the tabs: a chat's field, where the
        // words went, stays in sight under it (0.31).
        let area = Rect { x: main.x + (main.width - width) / 2, y: main.y + px(64.), width, height };
        let undo = (Style::Heading.wide("Undo") * self.glyphs.scale).ceil() as i32;
        let button = Rect { x: area.x + area.width - px(12.) - undo - px(6.), y: area.y, width: undo + px(12.), height: area.height };
        Some((area, button, words))
    }

    pub(super) fn draw_sent_notes(&self, marks: &mut Vec<Mark<'_>>) {
        let Some((area, button, words)) = self.sent_area() else { return };
        let mut p = Paint { marks, scale: self.glyphs.scale };
        let toast = crate::app::look::Toast { icon: None, words: &words, action: Some("Undo") };
        let _ = button;
        crate::app::look::toast(&mut p, area, &toast, false, &self.theme);
    }

    pub(super) fn describe_sent_notes(&self, rows: &mut String) {
        if let Some((area, button, words)) = self.sent_area() {
            rows.push_str(&format!("notes-sent {area} {words}\nbutton notes-sent-undo {button}\n"));
        }
    }

    /// A press on Undo brings the notes back; once the time is up the card
    /// takes nothing.
    pub(super) fn sent_notes_input(&mut self, view: View, event: &Event) -> bool {
        if self.sent_notes.as_ref().is_some_and(Sent::over) {
            self.sent_notes = None;
            view.request_frame();
        }
        let Event::Mouse(m) = event else { return false };
        let Some((area, button, _)) = self.sent_area() else { return false };
        if !area.contains(m.x, m.y) {
            return false;
        }
        if m.kind == MouseKind::Down && m.button == 0 && button.contains(m.x, m.y)
            && let Some(sent) = self.sent_notes.take()
        {
            for place in &sent.places {
                crate::app::line_notes::bring_back(place);
            }
            for origin in &sent.diff {
                self.words_taken_back(origin);
            }
            self.notes_marked(view);
        }
        // Only its Undo is its own: a press elsewhere on it goes to what is
        // under it, as the first line of a diff (0.31).
        button.contains(m.x, m.y) && matches!(m.kind, MouseKind::Down | MouseKind::Up)
    }
}

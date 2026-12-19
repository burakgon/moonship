//! The notes an agent was just given, when notes on lines of files were
//! among them: said at the foot of what is in front for a few seconds,
//! with Undo, which brings back every note the message took as it was,
//! the diff's too. They go only once the words are in the agent's prompt
//! or its chat's field; words cancelled, refused or gone elsewhere leave
//! them where they were.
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
    /// held leave now, the diff's and those on files, and only those that
    /// were in them. Said, with Undo, where notes on files went.
    pub(super) fn handed(&mut self, view: View, given: handing::Given) {
        let diff: usize = given.diff.iter().map(|origin| crate::app::changes::waiting_count(origin, self.changes.iter().chain(self.editors.reviews()), &self.notebooks)).sum();
        for origin in &given.diff {
            self.words_given(origin);
        }
        let files: usize = given.files.iter().map(crate::app::files::notes::given).sum();
        if files > 0 {
            let places = given.files.into_iter().map(|message| message.place).collect();
            self.sent_notes = Some(Sent { places, diff: given.diff, count: files + diff, since: Cell::new(None), waker: view.waker() });
        }
        view.request_frame();
    }

    /// The card and its Undo, while it is said.
    fn sent_area(&self) -> Option<(Rect, Rect, String)> {
        let sent = self.sent_notes.as_ref().filter(|s| !s.over())?;
        // The card of a Terminal opening is in the same place: its time
        // begins once it is in sight.
        if self.opening() {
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
        let area = Rect { x: main.x + (main.width - width) / 2, y: main.y + main.height - height - px(16.), width, height };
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
                crate::app::files::notes::bring_back(place);
            }
            for origin in &sent.diff {
                self.words_taken_back(origin);
            }
            view.request_frame();
        }
        // What is under the card is not pressed through it.
        matches!(m.kind, MouseKind::Down | MouseKind::Up)
    }
}

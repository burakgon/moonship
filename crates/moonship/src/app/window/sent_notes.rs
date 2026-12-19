//! The notes on lines of files an agent was just given: said at the foot of
//! what is in front for a few seconds, with Undo, which brings them back
//! as they were. They go only once the paste is in its Terminal; a paste
//! cancelled or gone elsewhere leaves them where they were.
use super::*;
use crate::app::card::{self, Paint};
use std::path::PathBuf;

/// How long it is said.
const SHOWN: Duration = Duration::from_secs(6);

pub(super) struct Sent {
    place: PathBuf,
    count: usize,
    since: Instant,
}

impl Sent {
    fn words(&self) -> String {
        if self.count == 1 { "1 note sent".to_owned() } else { format!("{} notes sent", self.count) }
    }
}

impl Viewer {
    /// The notes on files kept at `place` are in the agent's prompt.
    pub(super) fn file_notes_sent(&mut self, view: View, place: PathBuf) {
        let count = crate::app::files::notes::given(&place);
        if count > 0 {
            self.sent_notes = Some(Sent { place, count, since: Instant::now() });
            view.waker().wake_after(SHOWN + Duration::from_millis(20));
        }
        view.request_frame();
    }

    /// The card and its Undo, while it is said.
    fn sent_area(&self) -> Option<(Rect, Rect, String)> {
        let sent = self.sent_notes.as_ref().filter(|s| s.since.elapsed() < SHOWN)?;
        // The card of a Terminal opening is in the same place.
        if self.opening() {
            return None;
        }
        let px = |n: f64| (self.glyphs.scale * n).round() as i32;
        let words = sent.words();
        let undo = (Style::Message.wide("Undo") * self.glyphs.scale).ceil() as i32 + px(24.);
        let main = self.main_workspace();
        let width = ((Style::Tab.wide(&words) * self.glyphs.scale).ceil() as i32 + undo + px(46.)).min(main.width - px(24.)).max(0);
        let height = px(38.);
        let area = Rect { x: main.x + (main.width - width) / 2, y: main.y + main.height - height - px(16.), width, height };
        let button = Rect { x: area.x + area.width - px(6.) - undo, y: area.y + px(6.), width: undo, height: area.height - px(12.) };
        Some((area, button, words))
    }

    pub(super) fn draw_sent_notes(&self, marks: &mut Vec<Mark<'_>>) {
        let Some((area, button, words)) = self.sent_area() else { return };
        let chrome = self.theme.chrome;
        card::small(area, 10., self.glyphs.scale, &self.theme, marks);
        let mut p = Paint { marks, scale: self.glyphs.scale };
        let x = area.x + p.px(16.);
        p.text(Rect { x, width: button.x - x - p.px(8.), ..area }, &words, Style::Tab, Align::Start, chrome.label);
        p.fill(button, 6., card::tint(chrome.label, 0x14));
        p.text(button, "Undo", Style::Message, Align::Center, chrome.label);
    }

    pub(super) fn describe_sent_notes(&self, rows: &mut String) {
        if let Some((area, button, words)) = self.sent_area() {
            rows.push_str(&format!("notes-sent {area} {words}\nbutton notes-sent-undo {button}\n"));
        }
    }

    /// A press on Undo brings the notes back; once the time is up the card
    /// takes nothing.
    pub(super) fn sent_notes_input(&mut self, view: View, event: &Event) -> bool {
        if self.sent_notes.as_ref().is_some_and(|s| s.since.elapsed() >= SHOWN) {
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
            crate::app::files::notes::bring_back(&sent.place);
            view.request_frame();
        }
        // What is under the card is not pressed through it.
        matches!(m.kind, MouseKind::Down | MouseKind::Up)
    }
}

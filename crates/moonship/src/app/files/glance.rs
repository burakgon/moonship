//! A file over the chat that names it: looked at and not written in. It is
//! the file view itself, so that a table, a picture, a large file and Find
//! are here as they are in Files, with a head of its own: Open in Files,
//! and the × that gives the chat back.
use super::{
    Action, Files, Outcome,
    layout::{Bounds, Canvas, px, rect, right},
};
use crate::app::{
    glyphs::Style,
    icons::Icon,
    renderer::Mark,
    sidebar::Rect,
    text_keys,
    theme::Theme,
};
use desktop::window::{Event, Key, KeyKind, MouseKind, View, modifiers};

const SPACE: u16 = 0x31;
const PAGE_UP: u16 = 0x74;
const PAGE_DOWN: u16 = 0x79;
const HOME: u16 = 0x73;
const END: u16 = 0x77;
const UP: u16 = 0x7e;
const DOWN: u16 = 0x7d;
/// Its head says "Open in Files" from this width on, and shows its sign
/// alone where the pane is narrower.
const ROOMY: f64 = 520.;

impl Files {
    /// It is looked at over a chat from now on.
    pub fn over_chat(mut self, asks: &str) -> Box<Self> {
        self.glance = true;
        asks.clone_into(&mut self.asks);
        Box::new(self)
    }

    /// Whether what is asked of it would write in it or leave a note, which
    /// nothing does here.
    pub(super) fn only_looks(&self, a: Action) -> bool {
        use Action::*;
        self.glance && matches!(a, Save | SaveThen | Undo | Redo | ReplaceOne | ReplaceAll | AddNote | Revert | Keep | UseDisk | More)
    }

    /// The end of its head: "…", or over a chat the × and the way to Files.
    /// Where there is room for what comes before it.
    pub(super) fn head_end(&self, c: &mut Canvas, b: Bounds) -> i32 {
        let p = |x| px(b.scale, x);
        let head = b.head;
        let middle = |height: i32| head.y + (head.height - height) / 2;
        let last = rect(right(head) - p(38.), middle(p(28.)), p(28.), p(28.));
        if !self.glance {
            c.icon(Action::More, last, Icon::More, 16.);
            self.more_at.set(Some(last));
            return last.x - p(8.);
        }
        c.icon(Action::Close, last, Icon::Close, 16.);
        if f64::from(head.width) < ROOMY * b.scale {
            let out = rect(last.x - p(30.), last.y, p(28.), p(28.));
            c.icon(Action::InFiles, out, Icon::OpenOut, 15.);
            return out.x - p(8.);
        }
        let width = (Style::Message.wide("Open in Files") * b.scale).ceil() as i32 + p(24.);
        let out = rect(last.x - p(6.) - width, middle(p(24.)), width, p(24.));
        c.button(Action::InFiles, out, "Open in Files", Style::Message, c.theme.chrome.label);
        out.x - p(8.)
    }

    /// Draws it, or the small card of one on its way: where its caret is,
    /// while a field of it has the keys.
    pub fn glance_draw(&mut self, area: Rect, scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        let b = Bounds::new(self, area, scale);
        self.fit(b);
        self.lies_in(area, scale);
        let scene = self.scene(b, theme, true);
        marks.extend(scene.marks);
        scene.cursor.filter(|_| self.takes_words())
    }

    /// An SVG's picture and its text are drawn by the system, which needs
    /// the window for it.
    pub fn glance_keeps_up(&mut self, view: View) {
        if let (Some(preview), Some(e)) = (&mut self.preview, &self.editor)
            && let Some(drawing) = &mut preview.drawing
        {
            drawing.keep_up(view, &e.field.value);
        }
    }

    /// Why the one asked for did not come, in words, once nothing more is
    /// tried.
    pub fn did_not_come(&self) -> Option<String> {
        let o = self.opening.as_ref()?;
        let failed = self.stopped() && (self.issue.is_some() || o.refused.is_some());
        failed.then(|| self.on_its_way(o, 100_000, 1.).lines.join(" "))
    }

    /// Whether a field of it has the keys: Find's, Go to Line's, or that of
    /// its headings and definitions.
    pub fn takes_words(&self) -> bool {
        self.going.is_some()
            || self.outline.is_some()
            || self.current().and_then(|e| e.find.as_ref()).is_some_and(|f| f.focus)
            || self.big().is_some_and(super::big::Big::types)
    }

    /// Esc puts away what stands open in it, before the file itself.
    pub fn glance_puts_away(&mut self) -> bool {
        if self.outline.take().is_some() || self.going.take().is_some() {
            return true;
        }
        if self.margin.shows() {
            self.margin.close();
            return true;
        }
        if self.big_bar() {
            if let Some(big) = self.big_mut() {
                big.close_bar();
            }
            return true;
        }
        self.current_mut().is_some_and(|e| e.find.take().is_some())
    }

    /// Whether a pixel is on the small card of one on its way.
    pub fn coming_at(&self, area: Rect, scale: f64, x: f64, y: f64) -> bool {
        self.visible_opening().is_some() && Bounds::new(self, area, scale).panel.contains(x, y)
    }

    /// Nothing of it is under the pointer. Whether anything was.
    pub fn unlight(&mut self) -> bool {
        self.hover.take().is_some()
    }

    /// Its text from the line at its top, no more than `most` letters.
    pub fn reads_out(&self, most: usize) -> String {
        let Some(e) = self.current() else {
            return self.seen.as_deref().map(super::seen::Seen::facts).unwrap_or_default();
        };
        let from = e.rows.get(e.at_shown(e.top.max(0.) as usize).0).map_or(0, |row| row.start);
        e.field.value.get(from..).unwrap_or_default().chars().take(most).collect()
    }

    /// A key or a press on it. The arrows and the keys for a page move what
    /// is seen, for there is no caret to move.
    pub fn glance_input(&mut self, view: View, event: &Event, area: Rect, scale: f64, theme: &Theme) -> Outcome {
        if let Event::Key(k) = event
            && k.kind == Some(KeyKind::Down)
            && !self.takes_words()
            && let Some(to) = moves(k)
            && self.glance_moves(area, scale, to)
        {
            view.request_frame();
            return Outcome::Stay;
        }
        if let Event::Mouse(m) = event
            && m.kind == MouseKind::Down
            && let Some(e) = self.current_mut()
        {
            e.unlit = false;
        }
        self.input(view, event, area, scale, theme)
    }

    /// Whether it moved so: its text did, and what is no text has keys of
    /// its own.
    fn glance_moves(&mut self, area: Rect, scale: f64, to: To) -> bool {
        let page = Bounds::new(self, area, scale).page();
        let by = match to {
            To::Rows(rows) => rows,
            To::Pages(pages) => pages * (page - 1.).max(1.),
            To::Start => f64::NEG_INFINITY,
            To::End => f64::INFINITY,
        };
        if self.table.is_some() || self.previewing() {
            return false;
        }
        if let Some(big) = self.big_mut() {
            match to {
                To::Start => big.go_start(),
                To::End => big.go_end(),
                _ => big.scroll(by),
            }
            return true;
        }
        let Some(e) = self.current_mut() else { return false };
        e.scroll(by, page);
        true
    }
}

/// How far a key moves what is seen.
#[derive(Clone, Copy, Debug, PartialEq)]
enum To {
    Rows(f64),
    Pages(f64),
    Start,
    End,
}

fn moves(k: &Key) -> Option<To> {
    let k = &*text_keys::plain(k, false);
    let held = k.modifiers & (modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION) != 0;
    let shift = k.modifiers & modifiers::SHIFT != 0;
    Some(match k.code {
        UP if k.modifiers & modifiers::COMMAND != 0 => To::Start,
        DOWN if k.modifiers & modifiers::COMMAND != 0 => To::End,
        HOME => To::Start,
        END => To::End,
        UP if !held => To::Rows(-1.),
        DOWN if !held => To::Rows(1.),
        PAGE_UP => To::Pages(-1.),
        PAGE_DOWN => To::Pages(1.),
        SPACE if !held => To::Pages(if shift { -1. } else { 1. }),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::super::editor::Editor;
    use super::*;
    use crate::{app::connection::Connection, review::files::Document};

    fn key(code: u16, modifiers: usize) -> Key {
        Key { kind: Some(KeyKind::Down), code, modifiers, ..Default::default() }
    }

    #[test]
    fn its_keys_move_what_is_seen_and_change_nothing() {
        assert_eq!(moves(&key(DOWN, 0)), Some(To::Rows(1.)));
        assert_eq!(moves(&key(SPACE, modifiers::SHIFT)), Some(To::Pages(-1.)));
        assert_eq!(moves(&key(0, 0)), None);
        let mut file = *Files::empty(1, "/w/orbit".into(), Connection::new(None, false)).over_chat("Add to Chat");
        let text = "line\n".repeat(200);
        let doc = Document { path: "src/draw.rs".into(), text: text.clone(), revision: [5; 32], crlf: false, editable: false, created: 0 };
        file.editor = Some(Editor::new(doc, 1));
        let area = Rect { x: 0, y: 0, width: 800, height: 400 };
        file.fit(Bounds::new(&file, area, 1.));
        assert!(file.glance_moves(area, 1., To::Pages(1.)) && file.editor.as_ref().unwrap().top > 5.);
        assert!(!file.unsaved() && file.editor.as_ref().unwrap().field.value == text);
        for writes in [Action::Save, Action::Undo, Action::ReplaceAll, Action::AddNote, Action::Revert] {
            assert!(file.only_looks(writes), "{writes:?}");
        }
        assert!(!file.only_looks(Action::Find) && !file.only_looks(Action::Close));
        // What is open in it goes before it does.
        file.editor.as_mut().unwrap().search();
        assert!(file.takes_words() && file.glance_puts_away() && !file.glance_puts_away());
    }
}

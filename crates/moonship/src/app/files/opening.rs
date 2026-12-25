//! A named file can take two round trips to arrive. Own input from the
//! moment the link is followed, including while waiting for the catalog.
use super::{
    Action, Files, Job, Outcome, Retry,
    editor::Editor,
    layout::{Bounds, px},
};
use crate::app::{glyphs::Style, menus::Command, multiline, tasks_page::lines_of, text_field::visible, theme::Theme};
use crate::review::files::Issue;
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View, modifiers};
use std::time::{Duration, Instant};

/// What is said where the Terminal a file was to open through is in another
/// project by now.
pub(super) const ASTRAY: &str = "The project’s Terminal is in another folder now. Open a new tab in the project to open its files.";

pub(super) struct Opening {
    pub path: String,
    pub line: usize,
    pub draft: multiline::Editor,
    pub confirming: bool,
    reveal: Option<Instant>,
    pub rejected: bool,
    /// Why what was typed could not go into the file once it was there.
    pub refused: Option<&'static str>,
    /// When it was asked for: where its arc is in its turn.
    pub since: Instant,
}

impl Opening {
    pub fn new(view: View, path: String, line: usize) -> Box<Self> {
        // Fast reads should go straight to the file, with no dialog flash.
        let delay = Duration::from_millis(150);
        let reveal = Some(Instant::now() + delay);
        view.waker().wake_after(delay);
        Box::new(Self {
            path,
            line,
            draft: multiline::Editor::new(String::new()),
            confirming: false,
            reveal,
            rejected: false,
            refused: None,
            since: Instant::now(),
        })
    }

    pub fn wake(&mut self, view: View) {
        if self.reveal.is_some_and(|when| when <= Instant::now()) {
            self.reveal = None;
            view.request_frame();
        }
    }

    pub fn edited(&self) -> bool {
        !self.draft.field.value.is_empty() || !self.draft.field.composing.is_empty()
    }

    pub fn insert_into(&self, editor: &mut Editor) -> Result<(), &'static str> {
        if !self.edited() {
            return Ok(());
        }
        if !editor.doc.editable {
            return Err("It is read only. Copy what you typed.");
        }
        let field = &self.draft.field;
        let at = editor.field.cursor;
        // Use the ordinary editor's size, read-only and undo checks. Never
        // replay commands (particularly Save) against the new document.
        editor.replace(&field.value)?;
        editor.field.cursor = at + field.cursor;
        editor.field.anchor = at + field.anchor;
        editor.field.composing.clone_from(&field.composing);
        editor.field.composing_cursor = field.composing_cursor;
        Ok(())
    }
}

/// What went wrong with a file in front.
pub(super) fn trouble(issue: Issue) -> &'static str {
    match issue {
        Issue::Gone => "This file is no longer there.",
        Issue::Access => "This file could not be read. Check its permissions.",
        other => other.message(),
    }
}

/// What the card of a file on its way says and offers, from the card's left
/// edge.
pub(super) struct Said {
    /// Its words, in lines of `room` at `x`.
    pub lines: Vec<String>,
    pub x: i32,
    pub room: i32,
    /// Whether something is wrong; none while it asks about what was typed.
    pub wrong: Option<bool>,
    /// Its buttons, each with its words, its place and its width.
    pub buttons: Vec<(Action, &'static str, i32, i32)>,
}

impl Files {
    /// Whether nothing is asked for any more: a file on its way did not
    /// open.
    pub(super) fn stopped(&self) -> bool {
        self.pending.is_none() && self.seeing.is_none()
    }

    pub(super) fn visible_opening(&self) -> Option<&Opening> {
        self.opening
            .as_deref()
            .filter(|o| o.reveal.is_none() || o.edited() || o.rejected || self.stopped())
    }

    /// Whether a file on its way leaves the rest of the window in reach:
    /// until something is typed for it.
    pub(super) fn opening_yields(&self) -> bool {
        self.opening.as_ref().is_none_or(|o| !o.edited())
    }

    /// What went wrong with the file in front, for the line at its top. What
    /// is said of one on its way stands on that one's card.
    pub(super) fn trouble(&self) -> Option<&'static str> {
        self.issue.filter(|_| self.opening.is_none()).map(trouble)
    }

    /// The file on its way is wanted no more, and nothing said of it is
    /// left to be read as the one's in front.
    pub(super) fn give_up(&mut self) {
        if self.opening.take().is_some() {
            self.pending = None;
            self.seeing = None;
            self.issue = None;
            self.retry = Retry::default();
            self.notice = None;
            self.pressed = None;
            self.hover = None;
        }
    }

    /// The card of `o`, for its width.
    pub(super) fn on_its_way(&self, o: &Opening, width: i32, scale: f64) -> Said {
        let p = |n| px(scale, n);
        let name = visible(o.path.rsplit('/').next().unwrap_or(&o.path));
        // What went wrong, and what can be done about it.
        let two = |words: &str| match words.split_once(". ") {
            Some((what, then)) => (format!("{what}."), then.to_owned()),
            None => (words.to_owned(), String::new()),
        };
        let wrong = match (self.issue, o.refused) {
            (Some(Issue::Gone), _) => Some((format!("{name} is no longer in this project."), String::new())),
            (Some(Issue::Access), _) => Some((format!("{name} could not be read."), "Check its permissions.".to_owned())),
            (Some(issue), _) => Some(two(issue.message())),
            (None, Some(why)) => Some(two(why)),
            (None, None) => o.rejected.then(|| two("Input too large. Paste again after opening.")),
        };
        let offers: &[(Action, &str)] = match self.stopped() {
            _ if o.confirming => &[(Action::Cancel, "Keep"), (Action::Discard, "Discard")],
            true if o.refused == Some(ASTRAY) => &[(Action::Cancel, "Close")],
            true => &[(Action::Cancel, "Cancel"), (Action::Refresh, "Try Again")],
            false => &[(Action::Cancel, "Cancel")],
        };
        let mut end = width - p(6.);
        let buttons = offers
            .iter()
            .map(|&(action, title)| {
                let width = (Style::Tab.wide(title) * scale).ceil() as i32 + p(24.);
                let x = end - width;
                end = x - p(6.);
                (action, title, x, width)
            })
            .collect();
        let x = p(if o.confirming { 14. } else { 34. });
        let room = (end - x - p(4.)).max(0);
        let (lines, wrong) = match wrong {
            _ if o.confirming => (vec!["Discard what you typed?".to_owned()], None),
            Some((what, then)) => {
                let whole = format!("{what} {then}");
                let mut lines = vec![whole.trim_end().to_owned()];
                if (Style::Tab.wide(&lines[0]) * scale).ceil() as i32 > room {
                    lines = lines_of(&what, Style::Tab, room, 2, scale);
                    lines.extend(lines_of(&then, Style::Tab, room, 2, scale));
                }
                (lines, Some(true))
            }
            None if o.line > 1 => (vec![format!("Opening {name} at line {}", o.line)], Some(false)),
            None => (vec![format!("Opening {name}")], Some(false)),
        };
        Said { lines, x, room, wrong, buttons }
    }

    pub(super) fn opening_input(
        &mut self,
        view: View,
        event: &Event,
        b: Bounds,
        theme: &Theme,
    ) -> Outcome {
        use Action::*;
        // One that did not open takes no words: they were for a file that is
        // not there.
        let failed = self.stopped() && self.opening_yields();
        // What is asked of the file in front is for it.
        let its_own = match event {
            Event::Copy => true,
            Event::Command(n) => Command::numbered(*n) != Some(Command::CloseTerminal),
            _ => false,
        };
        if failed && its_own && self.path().is_some() {
            self.give_up();
            return self.input(view, event, b.area, b.scale, theme);
        }
        let target = if let Event::Mouse(m) = event
            && self.visible_opening().is_some()
        {
            self.scene(b, theme, false).hit(m.x, m.y)
        } else {
            None
        };
        let Some(o) = &mut self.opening else {
            return Outcome::Stay;
        };
        let mut action = None;
        let mut accepted = true;
        match event {
            Event::Key(k) if k.kind == Some(KeyKind::Down) => {
                let primary = k.modifiers & modifiers::COMMAND != 0
                    || (cfg!(target_os = "linux") && k.modifiers & modifiers::CONTROL != 0);
                if !k.composing && (k.code == 0x35 || primary && k.base.eq_ignore_ascii_case("w")) {
                    action = Some(Cancel);
                } else if failed {
                    action = (matches!(k.code, 0x24 | 0x4c) && !k.composing).then_some(Refresh);
                } else if !o.confirming {
                    accepted = match k.code {
                        0x24 | 0x4c if !k.composing && !primary => o.draft.insert("\n"),
                        0x30 if !k.composing && !primary => o.draft.insert("\t"),
                        _ => o.draft.key(view, k, b.body, b.scale),
                    };
                }
            }
            Event::Text(t) | Event::Paste(t) if !o.confirming && !failed => accepted = o.draft.insert(t),
            Event::Marked { text, selected } if !o.confirming && !failed => {
                o.draft.field.composing.clone_from(text);
                o.draft.field.composing_cursor = *selected;
            }
            Event::Copy if o.edited() => action = Some(Copy),
            Event::Command(n) => match Command::numbered(*n) {
                Some(Command::CloseTerminal) => action = Some(Cancel),
                Some(Command::SelectAll) => o.draft.select_all(),
                _ => {}
            },
            Event::Mouse(m) => {
                if !o.confirming && o.edited() && o.draft.mouse(m, b.body, b.scale) {
                    self.pressed = None;
                } else if m.kind == MouseKind::Down && m.button == 0 && failed && !b.panel.contains(m.x, m.y) {
                    // A press anywhere else puts the card away.
                    action = Some(Cancel);
                } else if m.kind == MouseKind::Down && m.button == 0 {
                    self.pressed = target;
                } else if m.kind == MouseKind::Up && m.button == 0 && self.pressed.take() == target
                {
                    action = target;
                } else if m.kind == MouseKind::Moved {
                    self.hover = target;
                    window::set_pointer(if target.is_some() {
                        Pointer::Link
                    } else if !o.confirming && o.edited() && b.body.contains(m.x, m.y) {
                        Pointer::Text
                    } else {
                        Pointer::Arrow
                    });
                }
            }
            Event::Scroll(s) if o.edited() && b.body.contains(s.x, s.y) => {
                o.draft.scroll(s.dy, s.precise, b.body, b.scale)
            }
            Event::Left => self.hover = None,
            _ => {}
        }
        o.rejected |= !accepted;
        view.request_frame();
        match action {
            Some(Copy) => {
                let f = &o.draft.field;
                let _ = view.set_pasteboard_text(f.selected_text().unwrap_or(&f.value));
            }
            Some(Cancel) if o.edited() => o.confirming = !o.confirming,
            Some(Discard | Cancel) => {
                self.give_up();
                if self.path().is_none() {
                    return Outcome::Close;
                }
            }
            Some(Refresh) => {
                o.refused = None;
                self.request(view, Job::Catalog);
            }
            _ => {}
        }
        Outcome::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::super::Pending;
    use super::*;
    use crate::{
        app::{connection::Connection, sidebar::Rect},
        review::files::Document,
    };
    use std::sync::mpsc;

    fn asked_for(path: &str) -> Box<Opening> {
        Box::new(Opening {
            path: path.into(),
            line: 1,
            draft: multiline::Editor::new(String::new()),
            confirming: false,
            reveal: None,
            rejected: false,
            refused: None,
            since: Instant::now(),
        })
    }

    fn with_in_front(path: Option<&str>) -> Files {
        let mut files = Files::empty(1, "/w/orbit".into(), Connection::new(None, false));
        files.editor = path.map(|path| Editor::new(Document { path: path.into(), text: "one\ntwo\n".into(), revision: [5; 32], crlf: false, editable: true, created: 0 }, 1));
        files
    }

    #[test]
    fn the_card_of_a_file_that_did_not_open_says_why_by_its_name() {
        let mut files = with_in_front(None);
        files.opening = Some(asked_for("src/closed.txt"));
        let said = |files: &Files, width: i32| {
            let said = files.on_its_way(files.opening.as_deref().unwrap(), width, 2.);
            for line in &said.lines {
                assert!((Style::Tab.wide(line) * 2.).floor() as i32 <= said.room, "{line}");
            }
            (said.lines.join(" | "), said.wrong, said.buttons.iter().map(|(_, title, ..)| *title).collect::<Vec<_>>())
        };
        // As wide as the card gets: what went wrong, and under it what can
        // be done, where one row has no room for both.
        for (issue, words) in [
            (Issue::Gone, "closed.txt is no longer in this project."),
            (Issue::Access, "closed.txt could not be read. | Check its permissions."),
            (Issue::Offline, "This computer is not connected. | Connect it and try again."),
        ] {
            files.issue = Some(issue);
            assert_eq!(said(&files, 920), (words.to_owned(), Some(true), vec!["Cancel", "Try Again"]));
        }
        files.issue = Some(Issue::Access);
        assert_eq!(said(&files, 1600).0, "closed.txt could not be read. Check its permissions.");
        // What was typed and could not go in stays said too.
        files.issue = None;
        files.opening.as_mut().unwrap().refused = Some("It is read only. Copy what you typed.");
        assert_eq!(said(&files, 920).0, "It is read only. Copy what you typed.");
        // On its way: only Cancel, until something is known.
        let (_answer, rx) = mpsc::channel();
        files.opening = Some(asked_for("src/closed.txt"));
        files.pending = Some(Pending { job: Job::Catalog, rx });
        assert_eq!(said(&files, 920), ("Opening closed.txt".into(), Some(false), vec!["Cancel"]));
    }

    #[test]
    fn a_file_on_its_way_holds_the_rest_up_only_once_something_is_typed_for_it() {
        let mut files = with_in_front(Some("README.md"));
        files.opening = Some(asked_for("src/closed.txt"));
        files.issue = Some(Issue::Access);
        assert!(files.alongside_tree() && files.can_switch() && !files.unsaved());
        // Its trouble is its own: the file in front has none.
        assert_eq!(files.trouble(), None);
        assert!(files.opening.as_mut().unwrap().draft.insert("abc"));
        assert!(!files.alongside_tree() && !files.can_switch());
        // The words are for the one on its way, not of the one in front.
        assert!(files.unsaved() && !files.edited());
        files.give_up();
        assert!(files.opening.is_none() && files.issue.is_none() && !files.unsaved());
        assert_eq!(files.path(), Some("README.md"));
        files.issue = Some(Issue::Gone);
        assert_eq!(files.trouble(), Some("This file is no longer there."));
    }

    /// Another file asked for from elsewhere waits for this one to be done
    /// with what it is at, and is not dropped without a word.
    #[test]
    fn a_file_that_makes_no_room_for_another_says_why() {
        let mut files = with_in_front(Some("README.md"));
        let said = |files: &Files| files.notice.map(|(said, _)| said);
        files.stays();
        assert_eq!(said(&files), None);
        let (_answer, rx) = mpsc::channel();
        // Its own save holds up nobody: only one that goes on to quit does.
        files.pending = Some(Pending { job: Job::Save(None), rx });
        assert!(files.can_switch());
        files.pending.as_mut().unwrap().job = Job::Save(Some(super::super::Goal::Command(23)));
        assert!(!files.can_switch());
        files.stays();
        assert_eq!(said(&files), Some("Still being saved. Try again in a moment."));
        (files.pending, files.opening) = (None, Some(asked_for("src/closed.txt")));
        assert!(files.opening.as_mut().unwrap().draft.insert("abc"));
        files.stays();
        assert!(files.opening.as_ref().unwrap().confirming);
    }

    /// What could not be read or saved while its repository was out of its
    /// project is no fault of the file any more once that is back. Only words
    /// that were to be saved are said not to be.
    #[test]
    fn a_file_whose_repository_is_back_has_nothing_wrong_with_it() {
        let mut files = with_in_front(Some("src/draw.rs"));
        let (_answer, rx) = mpsc::channel();
        files.pending = Some(Pending { job: Job::Catalog, rx });
        files.issue = Some(Issue::Changed);
        assert_eq!((files.waits_out(), files.issue, files.pending.is_none()), (None, None, true));
        files.editor.as_mut().unwrap().field.value.push_str("three\n");
        files.issue = Some(Issue::Changed);
        assert_eq!((files.waits_out(), files.issue), (None, None));
        // Of a save that came too late, or whose answer was lost, it is said
        // once, whatever the file was asked for since.
        for (lost, words) in [(false, "is not"), (true, "may not be")] {
            (files.untold, files.check_before_save) = (true, lost);
            let words = format!("draw.rs {words} saved. Its repository was taken out of the project.");
            assert_eq!((files.waits_out(), files.waits_out()), (Some(words), None));
        }
        // Any other trouble is the file's own.
        files.issue = Some(Issue::Access);
        assert_eq!((files.waits_out(), files.issue), (None, Some(Issue::Access)));
    }

    #[test]
    fn the_file_in_front_stays_in_view_under_the_card_which_alone_is_pressed() {
        let theme = Theme::named("dark").unwrap();
        let area = Rect { x: 40, y: 20, width: 1600, height: 1200 };
        let mut files = with_in_front(Some("README.md"));
        let before = Bounds::new(&files, area, 2.);
        let alone = files.scene(before, &theme, true);
        assert!(!alone.hits.is_empty() && alone.marks.len() > 5);
        files.opening = Some(asked_for("src/closed.txt"));
        files.issue = Some(Issue::Access);
        let b = Bounds::new(&files, area, 2.);
        assert!(b.panel.x > area.x && b.panel.y > before.body.y && b.panel.y + b.panel.height < area.y + area.height);
        let under = files.scene(b, &theme, true);
        assert!(under.marks.len() > alone.marks.len(), "{} {}", under.marks.len(), alone.marks.len());
        assert_eq!(under.hits.iter().map(|(action, _)| *action).collect::<Vec<_>>(), [Action::Cancel, Action::Refresh]);
        assert!(under.hits.iter().all(|(_, r)| r.x > b.panel.x && r.x + r.width < b.panel.x + b.panel.width && r.y > b.panel.y && r.y + r.height < b.panel.y + b.panel.height));
        // Laid out as it was, whatever is over it.
        let still = Bounds::document(&files, area, 2.);
        assert_eq!((still.head, still.body, still.code), (before.head, before.body, before.code));
        // With no file there, only the card is drawn over what is behind.
        files.editor = None;
        assert!(files.scene(Bounds::new(&files, area, 2.), &theme, true).marks.len() < under.marks.len() - 5);
    }
}

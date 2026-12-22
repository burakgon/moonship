//! What a press or a key does on the page.
use super::{Action, Changes, Outcome, gaps::Who, page::Piece, scene::{LINE, Scene}};
use crate::app::{glyphs::Style, look, menus::Command, renderer::Mark, shortcuts, sidebar::Rect, theme::Theme};
use desktop::window::{self, Event, Key, KeyKind, Mouse, MouseKind, Pointer, View, modifiers};
use std::borrow::Cow;

const TOO_LONG: &str = "A note holds up to 16 KB.";

impl Changes {
    /// Draws it, with a caret where it has the keys: gives back where that
    /// is, for a page that what is drawn after it would tell otherwise.
    pub fn draw(&mut self, view: View, area: Rect, scale: f64, theme: &Theme, keys: bool, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        self.room = Some((area, scale));
        if let Some(merge) = &mut self.merge {
            merge.draw(view, area, scale, theme, keys, marks);
            return None;
        }
        let g = self.geometry(area, scale);
        self.fit(&g);
        let scene = self.scene(&g, theme, keys, false);
        let caret = scene.caret.filter(|_| keys);
        if let Some(caret) = caret {
            view.set_text_cursor(caret.x.max(0) as usize, caret.y.max(0) as usize, caret.width.max(1) as usize, caret.height.max(1) as usize);
        }
        self.remember(&scene.hits);
        marks.extend(scene.marks);
        caret
    }

    pub fn describe(&self, area: Rect, scale: f64, theme: &Theme) -> String {
        if let Some(merge) = &self.merge {
            return merge.describe(area, scale, theme);
        }
        let scene = self.scene(&self.geometry(area, scale), theme, true, true);
        self.remember(&scene.hits);
        scene.words.unwrap_or_default()
    }

    /// Keeps what was shown, each press with what it is about.
    pub(super) fn remember(&self, hits: &[(Action, Rect)]) {
        *self.shown.borrow_mut() = hits.iter().map(|&(action, rect)| (action, rect, self.identity(action))).collect();
    }

    /// What a press is about, by the file's path and the version of its
    /// diff read, the line's own number in it, the note's own words: not by
    /// where they stand in a list that can be made anew between a frame
    /// and a press.
    pub(super) fn identity(&self, action: Action) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::hash::DefaultHasher::new();
        let file = |at: usize, hasher: &mut std::hash::DefaultHasher| {
            if let Some(section) = self.sections.get(at) {
                (&section.file.path, section.file.status, section.diff().map(|diff| diff.patch.digest)).hash(hasher);
            }
        };
        match action {
            Action::Fold(at) | Action::Open(at) | Action::StageFile(at) | Action::Whole(at) | Action::Row(at) | Action::Viewed(at) => file(at, &mut hasher),
            Action::StageHunk(spot) | Action::Line(spot) | Action::Extend(spot) | Action::Add(spot) => {
                file(spot.file as usize, &mut hasher);
                spot.line.hash(&mut hasher);
            }
            Action::Gap(at, which) => {
                file(at, &mut hasher);
                self.sections.get(at).and_then(|section| section.gaps.get(which)).map(|gap| gap.key).hash(&mut hasher);
            }
            Action::Note(at) | Action::Remove(at) => {
                // By the note's id in the store as well (0.31), so that a
                // like note in the same place is never taken for it.
                self.review.notes.get(at).map(|note| (note.id, &note.place.path, note.start, &note.body)).hash(&mut hasher);
            }
            _ => {}
        }
        hasher.finish()
    }

    /// Whether a press at `x`, `y` reaches what was shown there: the same
    /// press, about the same file, line, note or gap. Where what was shown
    /// has gone or changed since, nothing is pressed.
    pub(super) fn reaches(&self, hit: Option<Action>, x: f64, y: f64) -> bool {
        let shown = self.shown.borrow();
        if shown.is_empty() {
            return true;
        }
        let seen = shown.iter().rev().find(|(_, rect, _)| rect.contains(x, y));
        match (hit, seen) {
            (Some(hit), Some(&(action, _, identity))) => action == hit && identity == self.identity(hit),
            (None, _) => true,
            (Some(_), None) => false,
        }
    }

    /// Whether text of it has the keyboard.
    pub fn typing(&self) -> bool {
        if let Some(merge) = &self.merge {
            return merge.typing();
        }
        self.find.typing
            || self.filtering
            || self.picker.is_some()
            || self.writing().is_some()
            || self.given.as_ref().and_then(|given| given.filler.as_ref()).is_some_and(|filler| filler.typing())
    }

    /// Lays it out where it was drawn last, as it is now.
    fn laid(&mut self, area: Rect, scale: f64) -> super::scene::Geometry {
        let g = self.geometry(area, scale);
        self.fit(&g);
        g
    }

    pub fn input(&mut self, view: View, event: &Event, area: Rect, scale: f64, theme: &Theme) -> Outcome {
        if let Some(merge) = &mut self.merge {
            let outcome = merge.input(view, event, area, scale, theme, &self.connection, &self.home);
            return match outcome {
                super::conflicts::Done::Stay => Outcome::Stay,
                super::conflicts::Done::Close => {
                    self.merge = None;
                    Outcome::Close
                }
                super::conflicts::Done::Step(step) => Outcome::Merge(step),
                super::conflicts::Done::Ask(words) => Outcome::Ask(words, false),
                super::conflicts::Done::File(path) => Outcome::File(path, 1),
                super::conflicts::Done::Menu(under) => Outcome::Menu(under),
            };
        }
        let g = self.laid(area, scale);
        if self.picker.is_some() {
            return self.picker_input(view, event, &g);
        }
        // A key goes to the filler's gap that has the keys.
        if matches!(event, Event::Key(_) | Event::Text(_) | Event::Paste(_) | Event::Marked { .. } | Event::Copy)
            && let Some(filler) = self.given.as_mut().and_then(|given| given.filler.as_mut()).filter(|filler| filler.typing())
        {
            let outcome = filler.input(view, u64::MAX, Rect::default(), event, scale);
            self.dirty = true;
            view.request_frame();
            return outcome.unwrap_or(Outcome::Stay);
        }
        let field = self.editor_field(&g);
        let action = match event {
            Event::Mouse(mouse) => return self.mouse(view, mouse, &g, theme),
            Event::Scroll(scroll) => {
                match (field, self.writing()) {
                    (Some((sheet, field)), Some(editor)) if sheet.contains(scroll.x, scroll.y) => editor.body.scroll(scroll.dy, scroll.precise, field, scale),
                    _ if g.list.is_some_and(|list| list.contains(scroll.x, scroll.y)) => {
                        let rows = if scroll.precise { scroll.dy / 26. } else { scroll.dy };
                        let most = self.listed_files().len() as f64;
                        self.list_top = (self.list_top - rows).clamp(0., most);
                    }
                    _ if g.code.contains(scroll.x, scroll.y) => {
                        let (dy, dx) = if scroll.precise { (scroll.dy, scroll.dx) } else { (scroll.dy * LINE * 3., scroll.dx * LINE * 3.) };
                        self.top -= dy;
                        self.left -= dx;
                        (self.hovering, self.pinned) = (None, None);
                    }
                    _ => return Outcome::Stay,
                }
                None
            }
            Event::Left => {
                (self.hovering, self.pressed, self.dragging) = (None, None, false);
                None
            }
            Event::Key(key) if key.kind == Some(KeyKind::Down) => self.key(view, key, g.page(), field.map(|(_, field)| field), scale),
            Event::Text(text) | Event::Paste(text) => {
                self.write_in(view, text, matches!(event, Event::Paste(_)));
                None
            }
            Event::Marked { text, selected } => {
                let (find, filtering) = (self.find.typing, self.filtering);
                let field = match self.writing_mut() {
                    Some(editor) => &mut editor.body.field,
                    None if find => &mut self.find.field,
                    None if filtering => &mut self.filter,
                    None => return Outcome::Stay,
                };
                field.composing.clone_from(text);
                field.composing_cursor = *selected;
                None
            }
            Event::Copy => {
                let field = match self.writing() {
                    Some(editor) => Some(&editor.body.field),
                    None if self.find.typing => Some(&self.find.field),
                    None => self.filtering.then_some(&self.filter),
                };
                match field {
                    Some(field) => {
                        if let Some(text) = field.selected_text() {
                            let _ = view.set_pasteboard_text(text);
                        }
                        None
                    }
                    None => Some(Action::Copy),
                }
            }
            Event::Command(number) => {
                let by = |code| Key { kind: Some(KeyKind::Down), code, ..Key::default() };
                match Command::numbered(*number) {
                    Some(Command::CloseTerminal) => return Outcome::Close,
                    Some(Command::Find | Command::UseSelectionForFind) => Some(Action::Find),
                    Some(Command::NextChange) => Some(Action::NextChange),
                    Some(Command::PreviousChange) => Some(Action::PreviousChange),
                    Some(Command::WordWrap) => {
                        let _ = self.take_offer(view, super::Offer::Wrap);
                        None
                    }
                    Some(Command::FindNext) if self.find.open => Some(Action::NextMatch),
                    Some(Command::FindPrevious) if self.find.open => Some(Action::PrevMatch),
                    Some(Command::SelectAll) => {
                        if let Some(editor) = self.writing_mut() {
                            editor.body.select_all();
                        } else if self.find.typing {
                            self.find.field.select_all();
                        } else if self.filtering {
                            self.filter.select_all();
                        }
                        None
                    }
                    Some(Command::ScrollToTop) => self.move_by(view, &by(0x73), g.page()),
                    Some(Command::PageUp) => self.move_by(view, &by(0x74), g.page()),
                    Some(Command::PageDown) => self.move_by(view, &by(0x79), g.page()),
                    Some(Command::ScrollToBottom) => self.move_by(view, &by(0x77), g.page()),
                    _ => None,
                }
            }
            _ => return Outcome::Stay,
        };
        let outcome = action.map_or(Outcome::Stay, |action| self.activate(view, action));
        self.release();
        self.laid(area, scale);
        view.request_frame();
        outcome
    }

    /// Text goes to the note that is written, to find, or to the filter.
    fn write_in(&mut self, view: View, text: &str, pasted: bool) {
        if let Some(editor) = self.writing_mut() {
            editor.problem = (!editor.body.insert(text)).then_some(TOO_LONG);
            self.dirty = true;
        } else if self.find.typing {
            if self.find.field.insert(text, pasted) {
                self.scan(view);
            }
        } else if self.filtering && self.filter.insert(text, pasted) {
            self.list_top = 0.;
        }
    }

    fn key(&mut self, view: View, key: &Key, page: f64, field: Option<Rect>, scale: f64) -> Option<Action> {
        let held = key.modifiers;
        let shift = held & modifiers::SHIFT != 0;
        let primary = held & modifiers::COMMAND != 0 || cfg!(target_os = "linux") && held & modifiers::CONTROL != 0;
        let enter = matches!(key.code, 0x24 | 0x4c) && !key.composing;
        if let (Some(editor), Some(field)) = (self.writing_mut(), field) {
            let action = match key.code {
                0x35 if !key.composing => Some(Action::Cancel),
                // ⌘⏎ adds it, as on a file; ⏎ begins another line (0.31).
                _ if enter && primary => (!key.repeat).then_some(Action::Save),
                _ => {
                    editor.problem = (!editor.body.key(view, key, field, scale)).then_some(TOO_LONG);
                    None
                }
            };
            self.dirty = true;
            return action;
        }
        if key.composing {
            if self.find.typing || self.filtering {
                self.write_in(view, &key.text, false);
            }
            return None;
        }
        if key.code == 0x35 {
            return Some(Action::Back);
        }
        // ⌘⌫ discards the file in front, ⇧⌘⌫ every change: both ask first.
        if primary && key.code == 0x33 && !self.find.typing && !self.filtering && !key.repeat {
            return Some(Action::Discard(shift));
        }
        // ⌥↓ and ⌥↑ go to the next change and the one before, through all
        // the files.
        if held & modifiers::OPTION != 0 && matches!(key.code, 0x7d | 0x7e) && !primary {
            return Some(if key.code == 0x7e { Action::PreviousChange } else { Action::NextChange });
        }
        if primary {
            match key.base.to_ascii_lowercase().as_str() {
                "f" if !shift => return Some(Action::Find),
                "g" if self.find.open => return Some(if shift { Action::PrevMatch } else { Action::NextMatch }),
                "c" if !self.find.typing && !self.filtering => return Some(Action::Copy),
                _ => {}
            }
        }
        if self.find.typing {
            match key.code {
                0x7d => return Some(Action::NextMatch),
                0x7e => return Some(Action::PrevMatch),
                _ if enter => return Some(if shift { Action::PrevMatch } else { Action::NextMatch }),
                0x30 => self.find.typing = false,
                _ if self.find.field.edit_key(view, key) => self.scan(view),
                _ => {}
            }
            return None;
        }
        if self.filtering {
            match key.code {
                _ if enter => {
                    // Return goes to the first file found.
                    if let Some(&at) = self.listed_files().first() {
                        self.filtering = false;
                        return Some(Action::Row(at));
                    }
                }
                0x30 => self.filtering = false,
                _ if self.filter.edit_key(view, key) => self.list_top = 0.,
                _ => {}
            }
            return None;
        }
        if enter && !key.repeat {
            return match (primary, self.selected.is_some()) {
                (true, true) => Some(Action::Quote),
                (true, false) => (self.notes_waiting() > 0).then_some(Action::Send),
                (false, chosen) => chosen.then_some(Action::Comment),
            };
        }
        if primary || held & modifiers::CONTROL != 0 {
            return None;
        }
        self.move_by(view, key, page)
    }

    /// The arrows go through the lines and the files, the others through
    /// the page.
    fn move_by(&mut self, view: View, key: &Key, page: f64) -> Option<Action> {
        let whole = (page - LINE).max(LINE);
        self.pinned = None;
        match key.code {
            0x7b | 0x7c => self.next_file(view, key.code == 0x7b),
            0x7e | 0x7d => self.move_line(key.code == 0x7e, key.modifiers & modifiers::SHIFT != 0, page),
            0x74 => self.top -= whole,
            0x79 => self.top += whole,
            0x73 => self.top = 0.,
            0x77 => self.top = self.layout.height,
            _ => {}
        }
        None
    }

    /// The head of the file after the one at the top, or before it.
    fn next_file(&mut self, _view: View, back: bool) {
        let count = self.sections.len();
        if count == 0 {
            return;
        }
        let front = self.front().unwrap_or(0);
        let at_head = (self.layout.top_of(front) - self.top).abs() < 1.;
        let to = if back {
            if at_head { front.saturating_sub(1) } else { front }
        } else {
            (front + 1).min(count - 1)
        };
        self.top = self.layout.top_of(to);
    }

    /// Chooses the first line of the next change, or of the one before,
    /// through all the files, and brings it a third of the way down.
    pub(super) fn jump(&mut self, view: View, up: bool) {
        let starts = |diff: &super::Diff, at: usize| {
            let change = |at: usize| diff.lines.get(at).is_some_and(|line| matches!(line.kind, super::Kind::Add | super::Kind::Remove));
            change(at) && (at == 0 || !change(at - 1))
        };
        // From the chosen line, or the line at the page's top.
        let (file, line) = match self.selected {
            Some(line) => (self.at, Some(line)),
            None => {
                let front = self.front().unwrap_or(0);
                let first = self.layout.at(self.top);
                let line = self.layout.slots.get(first).and_then(|slot| match slot.piece {
                    Piece::Band(f, band) if f == front => self.sections.get(f).and_then(|section| section.display.line_of(&section.rows, band)),
                    _ => None,
                });
                (front, line.map(|line| if up { line } else { line.saturating_sub(1) }).or(if up { Some(0) } else { None }))
            }
        };
        let count = self.sections.len();
        let mut found = None;
        let order: Vec<usize> = if up { (0..=file.min(count.saturating_sub(1))).rev().collect() } else { (file..count).collect() };
        for at in order {
            let Some(diff) = self.sections.get(at).and_then(|section| section.diff()).cloned() else { continue };
            let lines = diff.lines.len();
            let hit = if at == file {
                match (line, up) {
                    (Some(line), true) => (0..line).rev().find(|&l| starts(&diff, l)),
                    (Some(line), false) => (line + 1..lines).find(|&l| starts(&diff, l)),
                    (None, true) => (0..lines).rev().find(|&l| starts(&diff, l)),
                    (None, false) => (0..lines).find(|&l| starts(&diff, l)),
                }
            } else if up {
                (0..lines).rev().find(|&l| starts(&diff, l))
            } else {
                (0..lines).find(|&l| starts(&diff, l))
            };
            if let Some(hit) = hit {
                found = Some((at, hit));
                break;
            }
        }
        let Some((at, line)) = found else {
            self.told(view, if up { "No change before this one" } else { "No change after this one" });
            return;
        };
        if let Some(section) = self.sections.get_mut(at)
            && !section.open
        {
            section.open = true;
            self.dirty = true;
        }
        self.focus(at);
        self.select(line, false);
        self.reveal = Some((at, Some(line)));
    }

    fn move_line(&mut self, up: bool, extend: bool, page: f64) {
        let Some(diff) = self.diff.clone() else {
            self.top += if up { -LINE } else { LINE };
            return;
        };
        let mut line = match self.selected {
            None => self.top_line_of(self.at),
            Some(line) => {
                let next = |at: usize| if up { at.checked_sub(1) } else { (at + 1 < diff.lines.len()).then_some(at + 1) };
                let mut at = next(line);
                while let Some(hidden) = at.filter(|&at| diff.silent(at)) {
                    at = next(hidden);
                }
                at.unwrap_or(line)
            }
        };
        while diff.silent(line) && line + 1 < diff.lines.len() {
            line += 1;
        }
        self.select(line, extend);
        if let Some(y) = self.line_y(self.at, line) {
            if y < self.top {
                self.top = y;
            } else if y + LINE > self.top + page {
                self.top = y + LINE - page;
            }
        }
    }

    /// Where the note written is, and its text in it.
    pub(super) fn editor_field(&self, g: &super::scene::Geometry) -> Option<(Rect, Rect)> {
        self.writing()?;
        let section = self.sections.get(self.at)?;
        let which = section.gaps.iter().position(|gap| gap.who == Who::Notes && gap.key == super::notes::EDITOR)?;
        let slot = self.layout.slots.iter().find(|slot| slot.piece == Piece::Gap(self.at, which))?;
        let rect = g.place(self.top, slot.y, slot.height);
        Some(self.sheet(g, rect))
    }

    fn mouse(&mut self, view: View, mouse: &Mouse, g: &super::scene::Geometry, theme: &Theme) -> Outcome {
        if let Some((_, field)) = self.editor_field(g)
            && self.writing_mut().is_some_and(|editor| editor.body.mouse(mouse, field, g.scale))
        {
            self.dirty = true;
            view.request_frame();
            return Outcome::Stay;
        }
        let scene = self.scene(g, theme, true, false);
        let hit = scene.at(mouse.x, mouse.y);
        // A press on what has gone or changed since it was shown does
        // nothing: the page is drawn again as it is now.
        // Only what acts on a file, a change or a note is held to this: a
        // press that only shows or chooses goes where it lands.
        let acts = matches!(hit, Some(Action::StageHunk(_) | Action::StageFile(_) | Action::Viewed(_) | Action::Remove(_) | Action::Note(_) | Action::Add(_) | Action::Gap(..)));
        if acts && matches!(mouse.kind, MouseKind::Down | MouseKind::Up) && mouse.button == 0 && !self.reaches(hit, mouse.x, mouse.y) {
            (self.pressed, self.dragging) = (None, false);
            view.request_frame();
            return Outcome::Stay;
        }
        // A press in a gap the filler draws is the filler's.
        if let Some(Action::Gap(at, which)) = hit
            && let Some(gap) = self.sections.get(at).and_then(|section| section.gaps.get(which)).filter(|gap| gap.who == Who::Filler).cloned()
            && let Some(&(_, _, rect)) = scene.gaps.iter().find(|(f, w, _)| *f == at && *w == which)
            && let Some(filler) = self.given.as_mut().and_then(|given| given.filler.as_mut())
        {
            let outcome = filler.input(view, gap.key, rect, &Event::Mouse(*mouse), g.scale);
            self.dirty = true;
            view.request_frame();
            return outcome.unwrap_or(Outcome::Stay);
        }
        let held = mouse.modifiers & modifiers::SHIFT != 0;
        let mut action = None;
        match mouse.kind {
            MouseKind::Moved => {
                window::set_pointer(match hit {
                    Some(Action::Body | Action::Filter) => Pointer::Text,
                    Some(Action::Find) => Pointer::Text,
                    Some(Action::Line(_) | Action::Gap(..)) | None => Pointer::Arrow,
                    Some(_) => Pointer::Link,
                });
                view.tool_tip(hit.and_then(|action| self.tip(action)).as_deref());
                if std::mem::replace(&mut self.hovering, hit) == hit {
                    return Outcome::Stay;
                }
            }
            // A right press on a line, or on a file's head or its row, has a
            // menu of what can be done with it.
            MouseKind::Down if mouse.second() => {
                (self.dragging, self.pressed) = (false, None);
                let (line, file) = match hit {
                    // A line's own buttons are a part of it.
                    Some(Action::Line(_) | Action::Add(_) | Action::StageHunk(_) | Action::Unfold(_)) => {
                        let under = scene.hits.iter().rev().find_map(|&(action, rect)| match action {
                            Action::Line(spot) if rect.contains(mouse.x, mouse.y) => Some(spot),
                            _ => None,
                        });
                        (under, None)
                    }
                    Some(Action::Fold(at) | Action::Open(at) | Action::StageFile(at) | Action::Viewed(at) | Action::Row(at) | Action::Whole(at)) => (None, Some(at)),
                    _ => (None, None),
                };
                if (line, file) == (None, None) || !self.end_note(view) {
                    return Outcome::Stay;
                }
                (self.find.typing, self.filtering) = (false, false);
                self.dirty = true;
                view.request_frame();
                return match (line, file) {
                    (Some(spot), _) => self.line_menu(spot),
                    (_, Some(at)) => self.file_menu(at),
                    _ => Outcome::Stay,
                };
            }
            MouseKind::Down if mouse.button == 0 => {
                let inside = matches!(hit, Some(Action::Body | Action::Save | Action::Cancel | Action::Delete));
                if !inside && !self.end_note(view) {
                    return Outcome::Stay;
                }
                if self.find.open && hit != Some(Action::Find) {
                    self.find.typing = false;
                }
                if hit != Some(Action::Filter) {
                    self.filtering = false;
                }
                if hit == Some(Action::Find) {
                    if !self.find.open {
                        action = Some(Action::Find);
                    } else {
                        self.find.typing = true;
                    }
                }
                if hit == Some(Action::Filter) {
                    self.filtering = true;
                    self.find.typing = false;
                }
                (self.dragging, self.pressed) = (false, hit);
                self.point_in_text(mouse, &scene, g.scale);
            }
            MouseKind::Dragged if mouse.button == 0 => {
                self.point_in_text(mouse, &scene, g.scale);
                if let (Some(Action::Line(first)), Some(Action::Line(to) | Action::Add(to))) = (self.pressed, hit)
                    && first.file == to.file
                    && (first != to || self.dragging)
                {
                    if !std::mem::replace(&mut self.dragging, true) {
                        self.find.close();
                        self.focus(first.file as usize);
                        self.select(first.line as usize, held);
                    }
                    self.select(to.line as usize, true);
                    self.dirty = true;
                }
            }
            MouseKind::Up if mouse.button == 0 => {
                self.point_in_text(mouse, &scene, g.scale);
                let same = self.pressed.take() == hit;
                if same && !std::mem::take(&mut self.dragging) {
                    action = match hit {
                        Some(Action::Line(spot)) if mouse.clicks == 2 => Some(Action::Add(spot)),
                        Some(Action::Line(spot)) if held => Some(Action::Extend(spot)),
                        Some(Action::Find | Action::Filter) => action,
                        _ if mouse.clicks == 1 || !matches!(hit, Some(Action::Line(_))) => hit,
                        _ => None,
                    };
                }
                self.dragging = false;
            }
            _ => {}
        }
        if let Some(Action::More | Action::Sources) = action {
            let rect = scene.rect_of(action.unwrap_or(Action::More)).unwrap_or_default();
            return if action == Some(Action::More) { Outcome::Menu(rect) } else { Outcome::Sources(rect) };
        }
        let outcome = action.map_or(Outcome::Stay, |action| self.activate(view, action));
        self.release();
        let g = self.geometry(g.area, g.scale);
        self.fit(&g);
        view.request_frame();
        outcome
    }

    /// Hands the pointer to what is looked for or filtered by, where it was
    /// pressed in its field.
    fn point_in_text(&mut self, mouse: &window::Mouse, scene: &Scene, scale: f64) {
        let Some(action @ (Action::Find | Action::Filter)) = self.pressed else { return };
        let Some(field) = scene.rect_of(action) else { return };
        if action == Action::Filter {
            self.filter.pointer_in(Style::Quiet, mouse, look::search_words(field, scale), scale);
        } else if self.find.typing {
            let words = self.find_words(field, scale);
            self.find.field.pointer_in(Style::Quiet, mouse, words, scale);
        }
    }

    /// A press beside a note ends it, and what is written is kept: false
    /// where it cannot be, and the note stays open.
    fn end_note(&mut self, view: View) -> bool {
        if self.writing().is_some() {
            self.save_note();
            if self.writing().is_some() {
                view.request_frame();
                return false;
            }
        }
        true
    }

    /// What the pointer rests on does, where it has no words.
    fn tip(&self, action: Action) -> Option<Cow<'static, str>> {
        // What a command of the menus does too says the keys it has now.
        let told = match action {
            Action::Find if !self.find.open => Some(("Find in all files", Command::Find)),
            Action::NextMatch => Some(("Next match", Command::FindNext)),
            Action::PrevMatch => Some(("Previous match", Command::FindPrevious)),
            _ => None,
        };
        if let Some((words, command)) = told {
            return Some(shortcuts::hint(words, command).into());
        }
        Some(Cow::Borrowed(match action {
            Action::Sources if self.given.is_none() => "What the diff is of: uncommitted work, this branch, a commit, a turn, or any branch",
            Action::EndFind => "Done (Esc)",
            Action::PreviousChange if cfg!(target_os = "linux") => "Previous change, in this file or the one before (Alt+Up)",
            Action::PreviousChange => "Previous change, in this file or the one before (⌥↑)",
            Action::NextChange if cfg!(target_os = "linux") => "Next change, in this file or the next (Alt+Down)",
            Action::NextChange => "Next change, in this file or the next (⌥↓)",
            Action::ExpandAll => "Open every file",
            Action::CollapseAll => "Fold every file to its head",
            Action::Fold(_) => "Fold or open this file",
            Action::StageHunk(spot) if self.stages_hunk(spot.file as usize, spot.line as usize) == Some(true) => "Take this change out of the commit",
            Action::StageHunk(_) => "Stage this change alone (git add -p)",
            Action::StageFile(at) if self.stages_file(at) == Some(true) => "Take this file out of the commit",
            Action::StageFile(_) => "Stage this file",
            Action::Viewed(_) => "Mark the file as viewed on GitHub",
            Action::Add(_) if self.given.as_ref().is_some_and(|given| given.comments) => "Comment on this line",
            Action::Add(_) => "Add a note",
            Action::Remove(_) => "Delete this note",
            Action::NotesHead(crate::app::line_notes::head::Part::More) => "Other Ways to Send",
            Action::More => "More",
            _ => return None,
        }))
    }
}

//! A Pane's copy mode. Keys wait in order while the Core answers a
//! motion, so even a yank typed straight after it takes its result.

use std::collections::VecDeque;
use std::sync::mpsc;

use desktop::window::{Key, KeyKind, View, modifiers};
use vt::{Motion, Shape};

use super::{Asker, Live, Pane, Place, Reply, Request, lock};
use crate::app::find_bar::{COPY_NAMES, MISSING, Says, Status};
use crate::app::renderer;
use crate::app::text_field::TextField;

/// A row as the Core numbers it, then a column.
type Point = (u64, u32);

/// The last character looked for on a line, to go to again.
#[derive(Clone)]
struct Jump {
    /// Whether to look after the cursor, else before it.
    forward: bool,
    /// Whether to stop one character short.
    till: bool,
    /// The character, which can have several code points.
    text: String,
}

/// What waits while the Core answers a motion or a search.
enum Input {
    Key(Key),
    /// Text, and whether it was pasted.
    Text(String, bool),
    Scroll(i64),
    Copy,
    Find,
    /// The card's Copy, which does what `y` does, and its Done, which does
    /// what Escape does.
    Yank,
    Done,
}

/// What to do with the text the Core sends back.
enum Destination {
    Clipboard,
    KeepSelection,
    Find(Point),
}

/// What the Pane must do before it can take the next key.
enum Action {
    Nothing,
    Leave,
    Ask(Request),
    /// A key for the text of the search being typed.
    Edit(Key),
    /// Open the Find bar with the first line selected, at its first cell.
    Find(String, Point),
}

/// One Pane's place in a Terminal and the keys that put it there.
pub(super) struct CopyMode {
    /// The Terminal to ask the Core about.
    id: u32,
    /// Where to return. None means the live screen, wherever it is then.
    entry: Option<u64>,
    /// The first row the Pane is to show, pinned as output arrives.
    top: u64,
    /// The oldest row the Core last said it kept.
    first: u64,
    /// Where the next motion starts.
    cursor: Point,
    /// The other end of a selection and its shape, if any.
    anchor: Option<(Point, Shape)>,
    /// The count typed for the next motion, zero while none is given.
    count: u32,
    /// The f, F, t or T waiting for a character.
    waiting: Option<char>,
    /// The jump to repeat with semicolon or comma.
    jump: Option<Jump>,
    /// While typing a search, whether it goes backwards and its text.
    prompt: Option<(bool, TextField)>,
    /// The direction and text of the last search submitted, for n and N.
    search: Option<(bool, String)>,
    /// The first and last cells of the current match, if it still holds.
    found: Option<Place>,
    /// Whether the bar must say that the search found nothing.
    missing: bool,
    /// The last resize seen, after which rows may have new numbers.
    reflowed: u64,
    /// Whether these places belong to the alternate screen.
    alternate: bool,
    /// The last change of the screen seen, to forget a stale match.
    version: u64,
    /// Keys and other input still to take, in the order they came.
    queue: VecDeque<Input>,
    /// Where the Core will answer the one request in flight.
    pending: Option<mpsc::Receiver<(Request, Reply)>>,
    /// Where the text asked for is to go.
    destination: Destination,
}

impl CopyMode {
    fn new(pane: &Pane, live: &Live) -> Self {
        let entry = pane.back.as_ref().map(|back| back.top);
        let top = entry.unwrap_or(live.top());
        let cursor = live.screen.cursor();
        let modes = live.screen.modes();
        let cursor = if entry.is_none() && modes.cursor_visible {
            (top + cursor.row as u64, cursor.col as u32)
        } else {
            (top + u64::from(live.screen.size().1) - 1, 0)
        };
        Self {
            id: pane.id, entry, top, cursor, first: pane.oldest_row(live).unwrap_or(0),
            anchor: None, count: 0, waiting: None, jump: None, prompt: None, search: None, found: None, missing: false,
            reflowed: live.reflowed, alternate: modes.alt_screen, version: live.version,
            queue: VecDeque::new(), pending: None, destination: Destination::Clipboard,
        }
    }

    /// What the bar says: the search being typed, after its sign, or what
    /// the mode does.
    pub(super) fn says(&self) -> Says<'_> {
        if let Some((backwards, text)) = &self.prompt {
            return Says { name: if *backwards { "?" } else { "/" }, text: Some(text), status: None, acts: false };
        }
        let [rest, letters, lines, block] = COPY_NAMES;
        let name = match self.anchor {
            None => rest,
            Some((_, Shape::Cells)) => letters,
            Some((_, Shape::Rows)) => lines,
            Some((_, Shape::Block)) => block,
        };
        let status = if self.missing {
            Some(MISSING.into())
        } else if let Some(key) = self.waiting {
            Some(key.to_string().into())
        } else {
            (self.count > 0).then(|| self.count.to_string().into())
        };
        Says { name, text: None, status: status.map(Status::Word), acts: self.anchor.is_some() || self.found.is_some() }
    }

    /// Whether what the last search found is still where it was, now that
    /// the screen changed: the history does not, and on the screen it is
    /// read again. So output that goes on does not take away what is to be
    /// copied.
    fn holds(&self, live: &Live) -> bool {
        let (Some((first, last)), Some((_, text))) = (self.found, &self.search) else { return false };
        let top = live.top();
        if last.0 < top {
            return first.0 >= self.first;
        }
        let row = |row: u64| (row + live.screen.history_total()).checked_sub(top);
        live.screen.find_shown(text).iter().any(|at| Some(at.first.0) == row(first.0) && at.first.1 == first.1 as usize && Some(at.last.0) == row(last.0) && at.last.1 == last.1 as usize)
    }

    /// The text of the search being typed.
    pub(super) fn sought(&mut self) -> Option<&mut TextField> {
        self.prompt.as_mut().map(|(_, text)| text)
    }

    fn clamp(&mut self, live: &Live) {
        let (cols, height) = live.screen.size();
        let screen = live.top();
        self.first = if live.screen.modes().alt_screen { screen } else { self.first.min(screen) };
        self.top = crate::between(self.top, self.first, screen);
        let clamp = |(row, col): Point| (crate::between(row, self.first, screen + u64::from(height) - 1), col.min(u32::from(cols) - 1));
        self.cursor = clamp(self.cursor);
        if let Some((anchor, _)) = &mut self.anchor {
            *anchor = clamp(*anchor);
        }
        // Scroll only enough to uncover the cursor.
        self.top = self.top.min(self.cursor.0).max(self.cursor.0.saturating_sub(u64::from(height) - 1));
    }

    fn scroll(&mut self, delta: i64, live: &Live, page: bool) {
        // A key can come after the reader took rows back from history
        // and before the App drew the change. Bound both ends afresh.
        self.clamp(live);
        let last = u64::from(live.screen.size().1) - 1;
        self.top = crate::between(self.top.saturating_add_signed(delta), self.first, live.top());
        if page {
            self.cursor.0 = self.cursor.0.saturating_add_signed(delta);
        }
        self.cursor.0 = crate::between(self.cursor.0, self.top, self.top + last);
    }

    fn motion(&mut self, motion: Motion, text: String) -> Action {
        self.found = None;
        let count = std::mem::take(&mut self.count).max(1);
        Action::Ask(Request::CopyMove { id: self.id, from: self.cursor, motion, count, text })
    }

    fn repeat_jump(&mut self, reverse: bool) -> Action {
        let Some(jump) = self.jump.clone() else { return Action::Nothing };
        self.motion(Motion::Char { forward: jump.forward != reverse, till: jump.till }, jump.text)
    }

    fn repeat_search(&mut self, reverse: bool) -> Action {
        let Some((backwards, text)) = &self.search else { return Action::Nothing };
        let backwards = *backwards != reverse;
        let from = self.found.filter(|_| !backwards).map_or(self.cursor, |(_, last)| last);
        Action::Ask(Request::CopyFind { id: self.id, from, text: text.clone(), backwards })
    }

    fn typed(&mut self, text: &str, pasted: bool) -> Action {
        if let Some((_, query)) = &mut self.prompt {
            query.insert(text, pasted);
        } else if let Some(key) = self.waiting
            && let Some(text) = vt::graphemes(text.lines().next().unwrap_or_default()).next()
            && !text.chars().any(char::is_control)
        {
            self.waiting = None;
            self.jump = Some(Jump { forward: key.is_ascii_lowercase(), till: matches!(key, 't' | 'T'), text: text.into() });
            return self.repeat_jump(false);
        }
        Action::Nothing
    }

    fn yank(&mut self, rest: bool, keep: bool) -> Action {
        self.destination = if keep { Destination::KeepSelection } else { Destination::Clipboard };
        let (a, b, shape) = if rest {
            (self.cursor, (self.cursor.0, u32::MAX), Shape::Cells)
        } else if let Some((anchor, shape)) = self.anchor {
            (anchor, self.cursor, shape)
        } else if let Some((first, last)) = self.found {
            (first, last, Shape::Cells)
        } else if keep {
            return Action::Nothing;
        } else {
            return Action::Leave;
        };
        Action::Ask(Request::CopyText { id: self.id, a, b, shape })
    }

    fn select(&mut self, shape: Shape) -> Action {
        self.anchor = match self.anchor {
            Some((_, current)) if current == shape => None,
            Some((anchor, _)) => Some((anchor, shape)),
            None => Some((self.cursor, shape)),
        };
        Action::Nothing
    }

    /// Take input in order up to the next operation that needs the Core.
    /// With no new input, resume where its last answer left the cursor.
    fn next(&mut self, live: &Live, input: Option<Input>) -> Action {
        if let Some(input) = input {
            self.queue.push_back(input);
        }
        while self.pending.is_none() && let Some(input) = self.queue.pop_front() {
            let action = match input {
                Input::Key(key) => self.key(&key, live),
                Input::Text(text, pasted) => self.typed(&text, pasted),
                Input::Copy => self.yank(false, true),
                Input::Yank => self.yank(false, false),
                Input::Done => match self.prompt.take() {
                    Some(_) => Action::Nothing,
                    None => Action::Leave,
                },
                Input::Find => {
                    let Some((a, shape)) = self.anchor else { continue };
                    let b = self.cursor;
                    let (row, col) = a.min(b);
                    let first = match shape { Shape::Cells => col, Shape::Rows => 0, Shape::Block => a.1.min(b.1) };
                    self.destination = Destination::Find((row, first + 1));
                    Action::Ask(Request::CopyText { id: self.id, a, b, shape })
                }
                Input::Scroll(rows) => {
                    self.scroll(rows, live, false);
                    self.motion(Motion::Stay, String::new())
                }
            };
            if !matches!(action, Action::Nothing) {
                return action;
            }
        }
        Action::Nothing
    }

    /// Resume the keys that were waiting for this answer. A blank first
    /// line given to Find leaves them in copy mode.
    fn answered(&mut self, live: &Live, reply: Reply) -> Action {
        self.pending = None;
        match reply {
            Reply::Moved { at, start } => {
                self.cursor = at;
                self.first = start;
            }
            Reply::Found { place, .. } => {
                self.found = place;
                self.missing = place.is_none();
                if let Some((at, _)) = place {
                    self.cursor = at;
                }
            }
            Reply::Text { text } => match self.destination {
                Destination::Find(from) => {
                    if let Some(line) = text.lines().next().filter(|line| !line.trim().is_empty()) {
                        return Action::Find(line.to_owned(), from);
                    }
                }
                Destination::Clipboard => return Action::Leave,
                Destination::KeepSelection => {}
            }
            _ => return Action::Leave,
        }
        self.clamp(live);
        self.next(live, None)
    }

    fn key(&mut self, key: &Key, live: &Live) -> Action {
        use modifiers::{COMMAND, CONTROL, OPTION, SHIFT};
        use Motion::*;
        let held = key.modifiers & (SHIFT | COMMAND | CONTROL | OPTION);
        let shift = held & SHIFT != 0;
        let typed = key.text.as_str();
        if key.composing {
            // Its text is all such a key gives. A question or a jump takes
            // it; otherwise a character alone is a key as any other, as
            // the ^ that a dead key and Space type on many keyboards.
            if self.prompt.is_some() || self.waiting.is_some() {
                return self.typed(typed, false);
            }
            let Some(c) = one(typed) else { return Action::Nothing };
            self.missing = false;
            return self.command(c, live);
        }
        self.missing = false;
        if self.prompt.is_some() {
            match key.code {
                0x35 => self.prompt = None,
                0x24 | 0x4c => {
                    if let Some((backwards, text)) = self.prompt.take() && !text.value.is_empty() {
                        self.search = Some((backwards, text.value));
                        self.found = None;
                        return self.repeat_search(false);
                    }
                }
                _ => return Action::Edit(key.clone()),
            }
            return Action::Nothing;
        }
        if key.code == 0x35 {
            return Action::Leave;
        }
        if self.waiting.is_some() {
            return if held & (COMMAND | CONTROL) == 0 { self.typed(typed, false) } else { Action::Nothing };
        }
        let rows = u64::from(live.screen.size().1);
        let count = i64::from(self.count.max(1));
        let page = (rows.saturating_sub(2).max(1) as i64) * count;
        let half = ((rows / 2).max(1) as i64) * count;
        let before = self.cursor;
        let arrows = match (held & !SHIFT, key.code) {
            (0, 0x7b) => Some(Left),
            (0, 0x7c) => Some(Right),
            (0, 0x7d) => Some(Down),
            (0, 0x7e) => Some(Up),
            (0, 0x73) => Some(LineStart),
            (0, 0x77) => Some(LineEnd),
            (0, 0x74 | 0x79) => {
                self.scroll(if key.code == 0x74 { -page } else { page }, live, true);
                Some(Stay)
            }
            (OPTION, 0x7b) if shift => Some(WordBackward),
            (OPTION, 0x7c) if shift => Some(WordForward),
            (COMMAND, 0x7b) if shift => Some(LineStart),
            (COMMAND, 0x7c) if shift => Some(LineEnd),
            (COMMAND, 0x7e) if shift => Some(HistoryTop),
            (COMMAND, 0x7d) if shift => Some(HistoryBottom),
            _ => None,
        };
        if let Some(motion) = arrows {
            if shift {
                self.anchor.get_or_insert((before, Shape::Cells));
            }
            return self.motion(motion, String::new());
        }
        if held == CONTROL {
            // By the control character the key types, which a keyboard
            // with no Latin letters types too.
            let (delta, page) = match key.characters.as_str() {
                "\u{16}" => return self.select(Shape::Block),
                "\u{2}" => (-page, true),
                "\u{6}" => (page, true),
                "\u{15}" => (-half, true),
                "\u{4}" => (half, true),
                "\u{19}" => (-count, false),
                "\u{5}" => (count, false),
                _ => return Action::Nothing,
            };
            self.scroll(delta, live, page);
            return self.motion(Stay, String::new());
        }
        if held & (COMMAND | CONTROL) != 0 {
            return Action::Nothing;
        }
        // By what the key types. Held with Option, that is what the layout
        // gives the two, as the { of a Turkish keyboard, Option and 7; where
        // Option is Alt, the two type nothing.
        let typed = if held & OPTION != 0 { one(typed) } else { key.characters.chars().next() };
        let Some(c) = typed else { return Action::Nothing };
        self.command(c, live)
    }

    /// What a character typed asks of copy mode.
    fn command(&mut self, c: char, live: &Live) -> Action {
        use Motion::*;
        let rows = u64::from(live.screen.size().1);
        let motion = match c {
            'q' => return Action::Leave,
            'y' | '\r' | '\u{3}' | 'D' => return self.yank(c == 'D', false),
            'v' => return self.select(Shape::Cells),
            'V' => return self.select(Shape::Rows),
            'o' => {
                if let Some((anchor, _)) = &mut self.anchor {
                    std::mem::swap(anchor, &mut self.cursor);
                    self.clamp(live);
                }
                return Action::Nothing;
            }
            '0' if self.count == 0 => LineStart,
            '0'..='9' => {
                self.count = self.count.saturating_mul(10).saturating_add(c as u32 - '0' as u32);
                return Action::Nothing;
            }
            'f' | 'F' | 't' | 'T' => {
                self.waiting = Some(c);
                return Action::Nothing;
            }
            ';' | ',' => return self.repeat_jump(c == ','),
            '/' | '?' => {
                self.prompt = Some((c == '?', TextField::default()));
                return Action::Nothing;
            }
            'n' | 'N' => return self.repeat_search(c == 'N'),
            'h' => Left, 'j' => Down, 'k' => Up, 'l' => Right,
            'w' => WordForward, 'b' => WordBackward, 'e' => WordEnd,
            'W' => BigWordForward, 'B' => BigWordBackward, 'E' => BigWordEnd,
            '^' => FirstNonBlank, '$' => LineEnd,
            'g' => HistoryTop, 'G' => HistoryBottom,
            '{' => ParagraphBackward, '}' => ParagraphForward,
            'H' | 'M' | 'L' => {
                let row = match c { 'H' => 0, 'M' => (rows - 1) / 2, _ => rows - 1 };
                self.cursor = (self.top + row, 0);
                Stay
            }
            _ => return Action::Nothing,
        };
        self.motion(motion, String::new())
    }
}

/// The character a key typed, if it typed one alone.
fn one(text: &str) -> Option<char> {
    let mut chars = text.chars();
    chars.next().filter(|_| chars.next().is_none())
}

impl Pane {
    /// Whether the Pane takes its keys for copy mode.
    pub fn copying(&self) -> bool {
        self.copy.is_some()
    }

    /// The cursor, top row and bar as the control channel tells them.
    pub fn describe_copy(&self) -> Option<String> {
        let copy = self.copy.as_ref()?;
        let Says { name, text, status, .. } = copy.says();
        let text = text.map_or("", |text| &text.value);
        let status = status.map_or(String::new(), |s| format!(" {s}"));
        let busy = if copy.pending.is_some() { " pending" } else { "" };
        Some(format!("{} {} {} {name}{text}{status}{busy}", copy.cursor.0, copy.cursor.1, copy.top))
    }

    /// Start where the program's cursor is shown, else at bottom left.
    pub fn enter_copy(&mut self, view: View) {
        if self.copying() { return }
        self.close_finding(view);
        self.selection = None;
        let mut copy = CopyMode::new(self, &lock(&self.live));
        let request = copy.motion(Motion::Stay, String::new());
        self.copy = Some(copy);
        self.low.set(false);
        self.advance_copy(view, request);
    }

    /// Give keys back to the program and show the page we came from.
    pub fn leave_copy(&mut self, view: View) {
        let Some(copy) = self.copy.take() else { return };
        if let Some(top) = copy.entry && top < lock(&self.live).top() {
            self.want(top.max(copy.first));
        } else {
            self.leave_history(view);
        }
        view.request_frame();
    }

    /// Take a press for copy mode, leaving releases alone.
    pub fn copy_key(&mut self, view: View, key: Key) {
        if key.kind == Some(KeyKind::Down) {
            self.copy_input(view, Input::Key(key));
        }
    }

    /// Take text pasted or committed by an input method.
    pub fn copy_typed(&mut self, view: View, text: String, pasted: bool) {
        self.copy_input(view, Input::Text(text, pasted));
    }

    /// Copy from the Edit menu, keeping the selection and the mode.
    pub fn copy_command(&mut self, view: View) {
        self.copy_input(view, Input::Copy);
    }

    /// Copy as `y` does, from the card: what is selected, or what a search
    /// found, and then the mode is over.
    pub fn copy_yank(&mut self, view: View) {
        self.copy_input(view, Input::Yank);
    }

    /// End the search being typed, or the mode, from the card.
    pub fn copy_done(&mut self, view: View) {
        self.copy_input(view, Input::Done);
    }

    /// Give the first line selected to the Find bar, for ⌘E.
    pub(super) fn find_copy(&mut self, view: View) {
        self.copy_input(view, Input::Find);
    }

    /// Whether copy mode awaits an answer from the Core.
    pub fn copy_pending(&self) -> bool {
        self.copy.as_ref().is_some_and(|copy| copy.pending.is_some())
    }

    /// Scroll by rows with the wheel or the View menu, keeping the cursor in sight.
    pub(super) fn copy_scroll(&mut self, view: View, rows: i64) {
        self.copy_input(view, Input::Scroll(rows));
    }

    fn copy_input(&mut self, view: View, input: Input) {
        let Some(copy) = &mut self.copy else { return };
        let action = copy.next(&lock(&self.live), Some(input));
        self.advance_copy(view, action);
    }

    fn advance_copy(&mut self, view: View, mut action: Action) {
        view.request_frame();
        let Some(copy) = &mut self.copy else { return };
        while let Action::Edit(key) = &action {
            if let Some(text) = copy.sought() {
                text.edit_key(view, key);
            }
            action = copy.next(&lock(&self.live), None);
        }
        match action {
            Action::Leave => return self.leave_copy(view),
            Action::Find(text, from) => return self.find_at(view, text, from),
            Action::Ask(request) => {
                let (send, receive) = mpsc::channel();
                if self.requests.send((request, Some(Asker::Reply(send)))).is_err() {
                    return self.leave_copy(view);
                }
                copy.pending = Some(receive);
            }
            Action::Nothing | Action::Edit(_) => {}
        }
        let top = copy.top;
        let screen = lock(&self.live).top();
        if top < screen && self.wanted != Some(top) {
            self.want(top);
        } else if top >= screen {
            self.leave_history(view);
        }
    }

    /// A Core from before copy mode refuses the request. Keep the same
    /// keys working over the page we have, without waiting for a Handoff.
    fn on_page(&self, request: Request) -> Reply {
        let live = lock(&self.live);
        let screen = self.shown(&live);
        let top = self.back.as_ref().map_or(live.top(), |back| back.top);
        // A live screen counts rows since its last snapshot. A page
        // fetched from history starts at zero.
        let base = screen.history_total();
        let local = |(row, col): Point| (base + row.saturating_sub(top), col as usize);
        let here = |(row, col): (u64, usize)| (row.saturating_sub(base) + top, col as u32);
        match request {
            Request::CopyMove { from, motion, count, text, .. } => Reply::Moved { at: here(screen.copy_motion(local(from), motion, count, &text)), start: top },
            Request::CopyText { a, b, shape, .. } => Reply::Text { text: screen.copy_text(local(a), local(b), shape) },
            Request::CopyFind { from, text, backwards, .. } => {
                let found = screen.start_copy_find(&text, local(from), backwards).step(screen, std::time::Duration::MAX).and_then(|answer| answer.found);
                Reply::Found { place: found.map(|hit| (here(hit.first), here(hit.last))), count: None }
            }
            _ => unreachable!(),
        }
    }

    /// Take the Core's answer if it came and go on with any keys typed ahead.
    pub(super) fn copy_answered(&mut self, view: View) {
        let Some(pending) = self.copy.as_ref().and_then(|copy| copy.pending.as_ref()) else { return };
        let reply = match pending.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => return self.leave_copy(view),
            Ok((request, Reply::Failed { reason })) if reason == "malformed request" => self.on_page(request),
            Ok((_, reply)) => reply,
        };
        let Some(copy) = &mut self.copy else { return };
        if let Reply::Text { text } = &reply
            && !matches!(copy.destination, Destination::Find(_))
            && !text.is_empty()
            && let Err(reason) = view.set_pasteboard_text(text)
        {
            eprintln!("moonship: cannot copy: {reason}");
        }
        let action = copy.answered(&lock(&self.live), reply);
        self.advance_copy(view, action);
    }

    /// Neither an output wake nor a frame can miss a scroll. The first
    /// one to see a new version asks for the pinned rows again, even when
    /// they all left the screen. The oldest of them may have been dropped.
    pub(super) fn refresh_copy(&mut self, live: &Live) {
        let Some(copy) = &mut self.copy else { return };
        if live.owed != 0 { return }
        let alternate = live.screen.modes().alt_screen;
        if live.reflowed != copy.reflowed || alternate != copy.alternate {
            // Another width breaks the lines anew. No selection or reply
            // made against the former rows is safe to use with the new ones.
            copy.reflowed = live.reflowed;
            copy.alternate = alternate;
            copy.anchor = None;
            copy.pending = None;
            copy.queue.clear();
            copy.first = 0;
            self.back = None;
            self.wanted = None;
            self.oldest = None;
        }
        if copy.version != live.version {
            copy.version = live.version;
            if !copy.holds(live) {
                copy.found = None;
            }
        }
        if let Some((oldest, reflowed)) = self.oldest && reflowed == live.reflowed {
            copy.first = copy.first.max(oldest);
        }
        copy.clamp(live);
        let top = copy.top;
        if top >= live.top() {
            self.wanted = None;
            self.back = None;
        } else if self.wanted != Some(top) || self.seen != live.version {
            self.want_at(top, live.version);
        }
    }

    /// The cursor relative to the page drawn, on the first cell of a character.
    pub(super) fn copy_cursor(&self, top: u64, screen: &vt::Screen) -> Option<vt::Cursor> {
        let (row, col) = self.copy.as_ref()?.cursor;
        let row = row.checked_sub(top)? as usize;
        if row >= usize::from(screen.size().1) { return None }
        let col = (col as usize).min(usize::from(screen.size().0) - 1);
        let col = if col > 0 && screen.line(row)[col].width() == 0 { col - 1 } else { col };
        Some(vt::Cursor { row, col })
    }

    /// The selection to draw on a page whose first row is `top`.
    pub(super) fn copy_selection(&self, top: u64) -> Option<renderer::Selection> {
        let copy = self.copy.as_ref()?;
        let (anchor, shape) = copy.anchor?;
        let point = |(row, col): Point| (row, col as usize);
        Some(renderer::Selection { top, a: point(anchor), b: point(copy.cursor), shape })
    }

    /// The match to mark while there is no selection over it.
    pub(super) fn copy_found(&self) -> Option<Place> {
        let copy = self.copy.as_ref()?;
        if copy.anchor.is_some() { None } else { copy.found }
    }
}

#[test]
fn what_a_search_found_is_kept_while_output_goes_on_and_forgotten_once_it_is_gone() {
    let live = super::tests::test_live(0, false);
    let mut pane = Pane::new(7, live.clone(), mpsc::channel().0, (10, 20), 2.0);
    let mut live = lock(&live);
    live.first = 10;
    live.screen.feed(b"\r\nan apple\r\nand");
    let mut copy = CopyMode::new(&pane, &live);
    copy.search = Some((false, "apple".into()));
    copy.found = Some(((11, 3), (11, 7)));
    pane.copy = Some(copy);
    let kept = |pane: &mut Pane, live: &mut Live, output: &[u8]| {
        live.screen.feed(output);
        live.version += 1;
        pane.refresh_copy(live);
        pane.copy_found().is_some()
    };
    assert!(kept(&mut pane, &mut live, b" a pear"));
    // Another line where it is, and it is not there any more.
    assert!(!kept(&mut pane, &mut live, b"\x1b[2;1Hthe apple"));
    pane.copy.as_mut().unwrap().found = Some(((11, 4), (11, 8)));
    // Scrolled off the screen it is in the history, which does not change,
    // until that keeps it no more.
    assert!(kept(&mut pane, &mut live, b"\x1b[5;1H\n\n\n"));
    assert_eq!(live.screen.history_total(), 3);
    pane.copy.as_mut().unwrap().first = 12;
    assert!(!kept(&mut pane, &mut live, b""));
}

/// A window made higher or lower gives the rows no other numbers: what the
/// keys chose stays chosen. Another width breaks the lines anew.
#[test]
fn what_the_keys_chose_is_kept_on_a_screen_of_another_height_and_let_go_of_at_another_width() {
    let live = super::tests::test_live(0, false);
    let mut pane = Pane::new(7, live.clone(), mpsc::channel().0, (10, 20), 2.0);
    let mut live = lock(&live);
    live.first = 100;
    let mut copy = CopyMode::new(&pane, &live);
    copy.anchor = Some(((101, 2), Shape::Rows));
    copy.cursor = (103, 1);
    pane.copy = Some(copy);
    let mut at = |live: &mut Live, cols: u16, rows: u16| {
        let before = live.screen.size().0;
        live.screen.resize(cols, rows);
        live.reflowed += u64::from(before != cols);
        live.version += 1;
        pane.refresh_copy(live);
        let copy = pane.copy.as_ref().unwrap();
        (copy.anchor, copy.cursor)
    };
    let chosen = (Some(((101, 2), Shape::Rows)), (103, 1));
    assert_eq!(at(&mut live, 20, 9), chosen);
    assert_eq!(at(&mut live, 20, 4), chosen);
    assert_eq!(at(&mut live, 12, 4).0, None);
}

#[test]
fn copy_mode_can_scroll_after_the_screen_takes_rows_back_before_the_next_frame() {
    let live = super::tests::test_live(0, false);
    let pane = Pane::new(7, live.clone(), mpsc::channel().0, (10, 20), 2.0);
    let mut live = lock(&live);
    live.first = 100;
    let mut copy = CopyMode::new(&pane, &live);
    copy.first = 98;
    copy.anchor = Some(((99, 2), Shape::Cells));
    // The reader changed the screen since the App last drew it. The
    // oldest row the App heard of is now past the live screen.
    live.first = 4;
    copy.scroll(-1, &live, true);
    assert_eq!((copy.first, copy.top, copy.cursor), (4, 4, (7, 0)));
    assert_eq!(copy.anchor, Some(((8, 2), Shape::Cells)));
    live.screen.feed(b"\x1b[?1049h");
    copy.first = 0;
    copy.scroll(-2, &live, false);
    assert_eq!(copy.top, live.top());
}

#[test]
fn copy_mode_never_draws_the_programs_cursor_and_scrolls_no_further_than_the_core_keeps() {
    let live = super::tests::test_live(0, false);
    let mut pane = Pane::new(7, live.clone(), mpsc::channel().0, (10, 20), 2.0);
    let mut live = lock(&live);
    live.first = 100;
    let mut copy = CopyMode::new(&pane, &live);
    // The oldest row a motion's answer tells bounds the next scroll at
    // once, before any page of the history has come to tell it.
    assert!(matches!(copy.answered(&live, Reply::Moved { at: (95, 0), start: 90 }), Action::Nothing));
    copy.scroll(-1000, &live, false);
    assert_eq!((copy.first, copy.top, copy.cursor), (90, 90, (94, 0)));
    // Its rows are in the history, and their page has not come: the Pane
    // shows the screen meanwhile, with no cursor at all, as the program's
    // is not where keys go.
    pane.copy = Some(copy);
    let view = pane.view(&live, ("", 0));
    assert!(view.copy_cursor.is_none() && !view.cursor);
    // On the page shown, copy mode's own is the one drawn; a row below
    // the page is no more on it than one above.
    live.first = 90;
    assert_eq!(pane.view(&live, ("", 0)).copy_cursor, Some(vt::Cursor { row: 4, col: 0 }));
    pane.copy.as_mut().unwrap().cursor = (95, 0);
    assert!(pane.view(&live, ("", 0)).copy_cursor.is_none());
}

#[test]
fn copy_mode_goes_by_what_a_key_types_with_option_a_dead_key_or_control() {
    use modifiers::{COMMAND, CONTROL, OPTION, SHIFT};
    let live = super::tests::test_live(0, false);
    let pane = Pane::new(7, live.clone(), mpsc::channel().0, (10, 20), 2.0);
    let live = lock(&live);
    let mut copy = CopyMode::new(&pane, &live);
    let asked = |action: Action| match action {
        Action::Ask(Request::CopyMove { motion, text, .. }) => Some((motion, text)),
        _ => None,
    };
    let goes = |motion: Motion| Some((motion, String::new()));
    // A Turkish keyboard types $ with Option and 4, } with Option and 0,
    // and another { with Option, Shift and 5: what the text input methods
    // make of the keys held is the key. Where Option is Alt they make
    // nothing of them, and the keys held are none of copy mode's; nor
    // are keys that type more than a character.
    for (code, held, typed, base, motion) in [
        (0x15, OPTION, "$", "4", Motion::LineEnd),
        (0x1d, OPTION, "}", "0", Motion::ParagraphForward),
        (0x17, OPTION | SHIFT, "{", "5", Motion::ParagraphBackward),
    ] {
        let key = Key { code, modifiers: held, characters: typed.into(), base: base.into(), text: typed.into(), ..Key::default() };
        assert_eq!(asked(copy.key(&key, &live)), goes(motion));
        for text in [String::new(), typed.repeat(2)] {
            let key = Key { text, ..key.clone() };
            assert!(matches!(copy.key(&key, &live), Action::Nothing));
        }
    }
    // Held with Command, or with Control and another, a key is none of
    // copy mode's, whatever the two type.
    for held in [COMMAND, COMMAND | SHIFT, CONTROL | SHIFT, CONTROL | OPTION] {
        let key = Key { modifiers: held, characters: "j".into(), text: "j".into(), ..Key::default() };
        assert!(matches!(copy.key(&key, &live), Action::Nothing));
    }
    // A dead key begins a ^ and types nothing yet; Space ends it, and the
    // ^ is the key. An â made of it is none, nor is a ^ typed twice, and
    // Escape, which the input method took, leaves nothing.
    let composing = |code, text: &str| Key { code, characters: " ".into(), text: text.into(), composing: true, ..Key::default() };
    assert!(matches!(copy.key(&composing(0x14, ""), &live), Action::Nothing));
    copy.missing = true;
    assert_eq!(asked(copy.key(&composing(0x31, "^"), &live)), goes(Motion::FirstNonBlank));
    assert!(!copy.missing);
    for (code, text) in [(0x00, "â"), (0x31, "^^"), (0x35, "")] {
        assert!(matches!(copy.key(&composing(code, text), &live), Action::Nothing));
    }
    // A jump waiting for its character takes the ^ for it, and a question
    // for what it looks for.
    let plain = |c: &str| Key { characters: c.into(), text: c.into(), ..Key::default() };
    assert!(matches!(copy.key(&plain("f"), &live), Action::Nothing));
    assert_eq!(asked(copy.key(&composing(0x31, "^"), &live)), Some((Motion::Char { forward: true, till: false }, "^".to_owned())));
    assert!(matches!(copy.key(&plain("/"), &live), Action::Nothing));
    assert!(matches!(copy.key(&composing(0x31, "^"), &live), Action::Nothing));
    assert_eq!(copy.prompt, Some((false, TextField::new("^".into(), false))));
    copy.prompt = None;
    // Return types nothing, and is known by its character all the same.
    let key = Key { code: 0x24, characters: "\r".into(), ..Key::default() };
    assert!(matches!(copy.key(&key, &live), Action::Leave));
    // Control and the key that types м on a Russian keyboard is ⌃V, by
    // the control character the two type.
    let key = Key { code: 0x09, modifiers: CONTROL, characters: "\u{16}".into(), base: "м".into(), ..Key::default() };
    assert!(matches!(copy.key(&key, &live), Action::Nothing));
    assert_eq!(copy.anchor, Some((copy.cursor, Shape::Block)));
    let key = Key { code: 0x20, modifiers: CONTROL, characters: "\u{15}".into(), base: "г".into(), ..Key::default() };
    assert_eq!(asked(copy.key(&key, &live)), goes(Motion::Stay));
}

#[test]
fn copy_mode_takes_the_keys_after_a_blank_selection_given_to_find() {
    let live = super::tests::test_live(0, false);
    let pane = Pane::new(7, live.clone(), mpsc::channel().0, (10, 20), 2.0);
    let live = lock(&live);
    let mut copy = CopyMode::new(&pane, &live);
    copy.select(Shape::Cells);
    assert!(matches!(copy.next(&live, Some(Input::Find)), Action::Ask(Request::CopyText { .. })));
    let (_answer, pending) = mpsc::channel();
    copy.pending = Some(pending);
    for c in ["v", "j"] {
        let key = Key { characters: c.into(), ..Key::default() };
        assert!(matches!(copy.next(&live, Some(Input::Key(key))), Action::Nothing));
    }
    let reply = Reply::Text { text: "  \nword".into() };
    assert!(matches!(copy.answered(&live, reply), Action::Ask(Request::CopyMove { motion: Motion::Down, .. })));
    assert_eq!(copy.anchor, None);
}

#[test]
fn copy_mode_keeps_keys_in_order_until_the_core_answers_each_motion() {
    let live = super::tests::test_live(0, false);
    let pane = Pane::new(7, live.clone(), mpsc::channel().0, (10, 20), 2.0);
    let live = lock(&live);
    let mut copy = CopyMode::new(&pane, &live);
    // The user types v2ly before an earlier motion has come back.
    let (_answer, pending) = mpsc::channel();
    copy.pending = Some(pending);
    for c in ["v", "2", "l", "y"] {
        let key = Key { characters: c.into(), ..Key::default() };
        assert!(matches!(copy.next(&live, Some(Input::Key(key))), Action::Nothing));
    }
    assert_eq!(copy.anchor, None);
    let moved = |col| Reply::Moved { at: (2, col), start: 0 };
    assert!(matches!(copy.answered(&live, moved(3)), Action::Ask(Request::CopyMove { from: (2, 3), motion: Motion::Right, count: 2, .. })));
    assert!(matches!(copy.answered(&live, moved(5)), Action::Ask(Request::CopyText { a: (2, 3), b: (2, 5), shape: Shape::Cells, .. })));
    assert!(matches!(copy.next(&live, None), Action::Nothing));
}

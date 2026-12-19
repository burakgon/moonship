//! Talking instead of typing, as the window has it (0.29): the key and the
//! menu's item, the presses on the microphones, where the words go, and
//! their landing there: in a chat's field and the New Workspace page's, as
//! if typed at the cursor; in a Terminal as a paste at its cursor, never
//! with a Return.
use super::*;
use crate::app::multiline::Editor;
use crate::app::voice::{self as talking, Hit, Landing};

/// The menu item's titles, as talking is.
const START: &str = "Start Talking";
const STOP: &str = "Stop Talking";

impl Viewer {
    /// Talking's settings as the file has them; talking ends when they turn
    /// it off. Starts it once: what hears, and the key the view takes.
    fn voice_sync(&mut self, view: View) {
        if self.voice.choices != self.settings.voice {
            self.voice.choices.clone_from(&self.settings.voice);
            if !self.voice.offered() && self.voice.busy() {
                self.voice.cancel();
            }
        }
        self.voice.begin(&view.waker());
        // The key and the menu's item are there while talking is.
        let offered = self.voice.offered();
        let title = if self.voice.listening() { STOP } else { START };
        if self.voice.titled != Some((offered, title)) {
            self.voice.titled = Some((offered, title));
            #[cfg(target_os = "macos")]
            {
                view.hold_keys(if offered { &[(talking::KEY_CODE, talking::KEY_HELD)] } else { &[] });
                let _ = view.hide_item(Command::Talk as isize, !offered);
                let _ = view.retitle(Command::Talk as isize, title);
            }
        }
    }

    /// Where words would go now: the field or the Terminal with the keys,
    /// if nothing covers it.
    fn voice_front(&self) -> Option<talking::Target> {
        let covered = self.confirmation.is_some()
            || self.notes.is_some()
            || self.pull_request.is_some()
            || self.computers.is_some()
            || self.screen.is_some()
            || self.finding.is_some()
            || self.agent_picker.is_some()
            || self.agents_card.is_some()
            || self.renaming.is_some()
            || self.hooking.is_some()
            || self.usage_popover.is_some()
            || self.starting.choosing();
        if covered {
            return None;
        }
        if self.starting.writing() {
            return Some(talking::Target::NewWork);
        }
        if self.changes.is_some() || self.files.is_some() && !self.for_terminal(&Event::Key(native::Key::default())) {
            return None;
        }
        let bar = self.bar.as_ref()?;
        if bar.browsers.active.is_some() || self.chats.typing(&self.connection, bar) {
            return None;
        }
        if self.talks.typing(&self.connection, bar) {
            return bar.selection().map(|id| talking::Target::Chat(self.connection.clone(), id));
        }
        let pane = self.panes.get(self.focused)?;
        if pane.talk || pane.copying() || pane.finding().is_some() || bar.selection() != Some(pane.id) {
            return None;
        }
        Some(talking::Target::Terminal(self.connection.clone(), pane.id))
    }

    /// Whether a card covers talking's controls.
    fn voice_covered(&self) -> bool {
        self.voice_front().is_none() && (self.has_dialog() && !self.starting.writing() || self.usage_popover.is_some())
    }

    /// The field a microphone at a point belongs to.
    fn voice_target_at(&self, x: f64, y: f64) -> Option<talking::Target> {
        if self.starting.writing() {
            return Some(talking::Target::NewWork);
        }
        let bar = self.bar.as_ref()?;
        let shown = bar.panes().iter().find(|s| s.part.contains(x, y) && self.talks.covers(&self.connection, bar, s.id))?;
        Some(talking::Target::Chat(self.connection.clone(), shown.id))
    }

    /// The names talking should know as written: each project's and
    /// workspace's.
    fn voice_names(&self) -> Vec<String> {
        let Some(bar) = &self.bar else { return Vec::new() };
        let mut names: Vec<String> = Vec::new();
        for w in &bar.projects.workspaces {
            let project = w.project.rsplit('/').next().unwrap_or_default();
            for name in [project, w.name.as_str()] {
                if !name.is_empty() && !names.iter().any(|n| n == name) {
                    names.push(name.to_owned());
                }
            }
        }
        names
    }

    /// An event, before anything else has it: whether talking took it.
    pub(super) fn voice_input(&mut self, view: View, event: &Event) -> bool {
        self.voice_sync(view);
        if !self.voice.possible() {
            return false;
        }
        let now = Instant::now();
        let taken = match event {
            Event::Wake => {
                let names = self.voice_names();
                if self.voice.wake(&view.waker(), &names, now) {
                    view.request_frame();
                }
                false
            }
            Event::Key(key) => {
                let (front, names) = (self.voice_front(), self.voice_names());
                self.voice.key(key, front, &names, &view.waker(), now)
            }
            Event::Command(n) if Command::numbered(*n) == Some(Command::Talk) => {
                let (front, names) = (self.voice_front(), self.voice_names());
                self.voice.toggle(front, &names, &view.waker(), now);
                true
            }
            Event::Focus(false) => {
                self.voice.blurred(now);
                false
            }
            Event::Mouse(mouse) => self.voice_mouse(view, mouse, now),
            Event::Left => {
                if self.voice.hover(None) {
                    view.request_frame();
                }
                false
            }
            _ => false,
        };
        self.voice_after(view, now);
        if taken {
            view.request_frame();
        }
        taken
    }

    fn voice_mouse(&mut self, view: View, mouse: &native::Mouse, now: Instant) -> bool {
        let at = talking::hit(mouse.x, mouse.y).filter(|_| !self.voice_covered());
        match mouse.kind {
            MouseKind::Moved => {
                let hit = at.map(|(hit, _)| hit);
                if self.voice.hover(hit) {
                    let look = talking::look();
                    view.tool_tip(hit.and_then(|hit| hit.tip(look.listening, look.refused)).as_deref());
                    view.request_frame();
                }
                if at.is_some() {
                    native::set_pointer(Pointer::Link);
                    return true;
                }
                false
            }
            MouseKind::Down if mouse.button == 0 => {
                let Some((hit, _)) = at else { return false };
                self.voice.pressed = Some(hit);
                if hit == Hit::Mic {
                    let target = self.voice_target_at(mouse.x, mouse.y);
                    // The chat it is in has the keys from now.
                    if let Some(talking::Target::Chat(_, id)) = &target
                        && self.bar.as_ref().and_then(Bar::selection) != Some(*id)
                    {
                        self.look_at(view, *id);
                    }
                    let names = self.voice_names();
                    self.voice.hit(Hit::Mic, target, &names, &view.waker(), now);
                }
                true
            }
            MouseKind::Dragged => self.voice.pressed.is_some(),
            MouseKind::Up if mouse.button == 0 => {
                let Some(held) = self.voice.pressed.take() else { return false };
                match held {
                    Hit::Mic => self.voice.release(now, true),
                    hit if at.is_some_and(|(at, _)| at == hit) => {
                        let names = self.voice_names();
                        self.voice.hit(hit, None, &names, &view.waker(), now);
                    }
                    _ => {}
                }
                true
            }
            _ => false,
        }
    }

    /// Lands the words that came to their end, opens what a note offers,
    /// and wakes the window when talking next needs it.
    fn voice_after(&mut self, view: View, now: Instant) {
        for landing in self.voice.take_landing() {
            self.voice_land(view, landing, now);
        }
        for page in self.voice.take_opening() {
            if page == talking::SETTINGS {
                if self.screen.is_none() {
                    self.toggle_settings(view);
                }
                let now = crate::app::settings_screen::Now { settings: &self.settings, chosen: self.remembered };
                if let Some(card) = &mut self.screen {
                    card.show_voice(&now, self.size, self.glyphs.scale);
                }
            } else if self.control {
                self.links_opened.push(page.to_owned());
            } else if let Err(reason) = native::open_url(page) {
                eprintln!("moonship: {reason}");
            }
        }
        self.voice.schedule(&view.waker(), now);
        self.voice_sync(view);
    }

    /// The field words go in, if it is still there.
    fn voice_editor(&mut self, target: &talking::Target) -> Option<&mut Editor> {
        match target {
            talking::Target::Chat(route, id) => self.talks.composer(route, *id).map(|c| &mut c.editor),
            talking::Target::NewWork => self.starting.card_mut().map(|card| &mut card.composer.editor),
            talking::Target::Terminal(..) => None,
        }
    }

    /// Puts what was heard where it goes: at the cursor of its field, as a
    /// step of its own to undo, or at the Terminal's cursor as a paste.
    /// Where the field went, it goes on the clipboard.
    fn voice_land(&mut self, view: View, landing: Landing, now: Instant) {
        let Landing { target, text, then_return } = landing;
        let in_front = self.voice_front().is_some_and(|front| front.same(&target));
        let landed = match &target {
            talking::Target::Terminal(route, id) => {
                let index = self.panes.iter().position(|pane| pane.id == *id).filter(|_| route.same(&self.connection));
                match index {
                    Some(index) => {
                        // One line: a Return never goes with it.
                        let line = text.split(['\r', '\n']).map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
                        // A space before it where it would touch a word
                        // left of the cursor.
                        let before = self.panes.get(index).map(|pane| {
                            let live = lock(&pane.live);
                            let (cursor, rows) = (live.screen.cursor(), usize::from(live.screen.size().1));
                            if cursor.row >= rows {
                                return String::new();
                            }
                            live.screen.line(cursor.row).get(..cursor.col).map(|cells| cells.iter().map(|cell| live.screen.text(cell)).collect()).unwrap_or_default()
                        });
                        let (lead, _) = talking::words::spacing(before.as_deref().unwrap_or_default(), &line, "");
                        let line = format!("{lead}{line}");
                        self.terminal_paste(view, index, line);
                        true
                    }
                    None => false,
                }
            }
            field => match self.voice_editor(field) {
                Some(editor) => {
                    editor.heard = None;
                    let f = &editor.field;
                    let (start, end) = f.selection().unwrap_or((f.cursor, f.cursor));
                    let before = f.value.get(..start).unwrap_or_default();
                    let after = f.value.get(end..).unwrap_or_default();
                    let (lead, trail) = talking::words::spacing(before, &text, after);
                    let spaced = format!("{lead}{text}{trail}");
                    editor.insert(&spaced)
                }
                None => false,
            },
        };
        if !landed {
            if let Err(reason) = view.set_pasteboard_text(&text) {
                eprintln!("moonship: {reason}");
            }
            self.voice.lost(now);
            return;
        }
        match &target {
            talking::Target::Chat(route, id) => {
                if let Some(composer) = self.talks.composer(route, *id) {
                    composer.keep();
                }
            }
            talking::Target::NewWork => self.starting.keep(),
            talking::Target::Terminal(..) => {}
        }
        // Where Return sends, and the field is still the one in front, it
        // goes as if pressed.
        if then_return && in_front {
            let enter = native::Key { kind: Some(KeyKind::Down), code: 0x24, ..native::Key::default() };
            match target {
                talking::Target::NewWork => {
                    self.starting_input(view, &Event::Key(enter));
                }
                talking::Target::Chat(..) => {
                    self.chat_input(view, &Event::Key(enter));
                }
                talking::Target::Terminal(..) => {}
            }
        }
        view.request_frame();
    }

    /// Before a frame: what talking draws, and the words heard shown in
    /// the field they go in.
    pub(super) fn voice_frame(&mut self) {
        if !self.voice.possible() {
            return;
        }
        let now = Instant::now();
        self.voice.frame(now);
        let ghost = self.voice.ghost(now);
        if let Some(was) = self.voice.shown.take()
            && ghost.as_ref().is_none_or(|(target, _)| !target.same(&was))
            && let Some(editor) = self.voice_editor(&was)
        {
            editor.heard = None;
        }
        if let Some((target, shown)) = ghost {
            if let Some(editor) = self.voice_editor(&target) {
                editor.heard = Some(shown);
            }
            self.voice.shown = Some(target);
        }
    }

    /// Draws what talking shows over a Terminal it listens into.
    pub(super) fn draw_voice(&self, over: &mut Vec<Mark<'_>>) {
        let look = talking::look();
        let id = look.terminal.as_ref().map(|(id, ..)| *id).or(look.note_terminal);
        let (Some(id), Some(bar)) = (id, &self.bar) else { return };
        if self.voice_covered() {
            return;
        }
        if let Some(shown) = bar.panes().iter().find(|s| s.id == id) {
            talking::terminal(id, shown.room, self.glyphs.scale, &self.theme, over);
        }
    }

    /// Talking in words, for the seam.
    pub(super) fn describe_voice(&self, rows: &mut String) {
        self.voice.describe(Instant::now(), rows);
    }
}

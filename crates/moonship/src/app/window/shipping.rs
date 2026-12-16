//! The panel's Changes in the window: which workspace it is about, who gets
//! a press on it, and what that opens.
use super::*;
use crate::app::changes::Shown;
use crate::app::menus::Reach;
use crate::app::shipping::{Front, Outcome as Pressed, Seeing, Step};

impl Viewer {
    /// Where the panel shows Changes, if it does.
    fn changes_area(&self) -> Option<Rect> {
        self.bar.as_ref().filter(|bar| bar.panel == sidebar::Panel::Changes).and_then(Bar::panel_area)
    }

    /// The workspace the panel is about. While a computer has not said
    /// whether it keeps any, nothing is asked.
    fn shipped(&self, view: View) -> Option<Front> {
        let bar = self.bar.as_ref()?;
        if !bar.projects.ready && bar.projects.error.is_none() {
            return None;
        }
        let (terminal, ws) = (bar.focus()?, bar.workspace_in_front()?);
        Some(Front {
            connection: self.connection.clone(),
            id: ws.id.clone(),
            terminal,
            folder: bar.works_in(terminal).unwrap_or_default().to_owned(),
            pulse: bar.pulse(ws, self.panes.iter().filter_map(|pane| Some((pane.id, pane.row()?)))),
            panel: self.changes_area().is_some() && if self.control { self.visible } else { view.on_screen() },
            active: self.in_front(view),
        })
    }

    pub(super) fn tend_shipping(&mut self, view: View) {
        let front = self.shipped(view);
        let workspace = front.as_ref().map(|front| front.id.clone());
        if self.shipping.tend(view, front, Instant::now()) {
            view.request_frame();
        }
        // The diff goes along with what the panel reads, and so do the
        // letters in the tree.
        let told = self.shipping.told();
        if let Some(changes) = self.changes.as_mut().filter(|changes| Some(&changes.home.workspace) == workspace.as_ref()) {
            changes.follow(view, &told);
        }
        if let Some(bar) = self.bar.as_ref().filter(|bar| bar.panel == sidebar::Panel::Files && bar.panel().is_some()) {
            let folder = bar.focus().and_then(|id| bar.works_in(id)).unwrap_or_default();
            self.explorer.follow(view, &self.connection, folder, told.looks);
        }
        let pill = self.shipping.pill();
        if let Some(bar) = &mut self.bar
            && std::mem::replace(&mut bar.pill, pill) != pill
        {
            self.place();
            view.request_frame();
        }
    }

    /// What of the changes the card shows.
    fn shown_change(&self) -> Option<Shown> {
        match self.behind() {
            Some(key) => self.editors.review(key),
            None => self.changes.as_ref(),
        }?
        .shown()
    }

    fn seeing(&self, area: Rect) -> Seeing {
        Seeing {
            area,
            scale: self.glyphs.scale,
            step: self.bar.as_ref().map_or(0, Bar::step),
            now: SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |since| since.as_secs()),
            front: self.shown_change(),
        }
    }

    /// Draws it, and tells where the caret is while a message is written.
    pub(super) fn draw_shipping(&self, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        self.shipping.draw(&self.seeing(self.changes_area()?), &self.theme, marks)
    }

    pub(super) fn describe_shipping(&self) -> String {
        self.changes_area().map(|area| self.shipping.describe(&self.seeing(area), &self.theme)).unwrap_or_default()
    }

    /// Whether an arc turns in the panel.
    pub(super) fn shipping_turns(&self) -> bool {
        self.changes_area().is_some() && self.shipping.turns()
    }

    /// Whether keys go to the message of a commit.
    pub(super) fn writing_message(&self) -> bool {
        self.changes_area().is_some() && self.shipping.typing()
    }

    pub(super) fn shipping_input(&mut self, view: View, event: &Event) -> bool {
        if self.tool_in_front() || self.pressed.is_some() || self.held.is_some() {
            return false;
        }
        // A command passes the message by, whether it comes from a menu or
        // by its keys, and what it opens has the keys then.
        let command = match event {
            Event::Command(number) => Command::numbered(*number),
            Event::Key(key) if key.kind == Some(KeyKind::Down) && !key.composing => shortcut_of(key),
            _ => None,
        };
        if command.is_some_and(|command| command.reach() != Reach::Document) {
            if matches!(command.map(Command::reach), Some(Reach::Front | Reach::Terminal)) {
                self.shipping.let_go();
            }
            return false;
        }
        let Some(area) = self.changes_area() else { return false };
        if let Event::Mouse(mouse) = event
            && self.bar.as_ref().is_some_and(|bar| bar.panel_grip(mouse.x, mouse.y))
        {
            return false;
        }
        let leaves = self.bar.as_ref().and_then(Bar::workspace_in_front).is_some_and(|ws| !ws.main());
        let look = self.seeing(area);
        let Some(pressed) = self.shipping.input(view, event, &look, leaves, &self.theme) else { return false };
        if matches!(event, Event::Mouse(mouse) if mouse.kind == MouseKind::Moved) {
            self.forget_pointer(view);
        }
        if matches!(event, Event::Copy) && std::mem::take(&mut self.copy_wanted) {
            reply_text(&view.pasteboard_text().unwrap_or_default());
        }
        self.shipped_press(view, pressed);
        true
    }

    fn shipped_press(&mut self, view: View, pressed: Pressed) {
        match pressed {
            Pressed::Stay => {}
            Pressed::Show(what, name) => self.open_change(view, what, &name),
            Pressed::Url(url) => self.open(&url),
            Pressed::Open => self.open_pull_request(view),
            Pressed::Delete => {
                if let Some(id) = self.bar.as_ref().and_then(Bar::workspace_in_front).map(|ws| ws.id.clone()) {
                    self.delete_workspace(view, &id);
                }
            }
            Pressed::Menu(steps, rect) => self.steps_menu(view, steps, rect),
            Pressed::About(path, gone) => self.change_menu(view, path, gone),
        }
        view.request_frame();
    }

    /// A step chosen from the menu under the button.
    pub(super) fn take_step(&mut self, view: View, step: Option<Step>) {
        match step {
            Some(step) => {
                let pressed = self.shipping.take(view, step);
                self.shipped_press(view, pressed);
            }
            None => {
                self.shipping.refresh();
                self.tend_shipping(view);
            }
        }
    }

    /// Where the panel lay over the card, the card is in sight again.
    pub(super) fn unveil(&mut self) {
        if self.bar.as_mut().is_some_and(|bar| bar.peek_panel(false)) {
            self.place();
        }
    }

    pub(super) fn open_change(&mut self, view: View, what: Shown, name: &str) {
        self.unveil();
        self.open_review(view, Some(what), name);
    }

    /// The file itself, as it is on disk.
    pub(super) fn open_changed_file(&mut self, view: View, path: String) {
        if let Some(id) = self.bar.as_ref().and_then(Bar::focus) {
            self.open_file(view, id, path, 1);
        }
    }

    pub(super) fn copy_changed_path(&mut self, view: View, path: &str) {
        let Some(folder) = self.bar.as_ref().and_then(Bar::workspace_in_front).map(|ws| ws.folder.clone()) else { return };
        if let Some(path) = Path::new(&folder).join(path).to_str() {
            let _ = view.set_pasteboard_text(path);
        }
    }

    /// Opens the panel at Changes, or closes it there.
    pub(super) fn toggle_changes(&mut self, view: View) {
        let Some(bar) = &mut self.bar else { return };
        let shown = bar.panel().is_some() && bar.panel == sidebar::Panel::Changes;
        bar.panel = sidebar::Panel::Changes;
        if shown || bar.panel().is_none() {
            self.toggle_panel(view);
        }
        view.request_frame();
    }

    fn open_pull_request(&mut self, _view: View) {}
}

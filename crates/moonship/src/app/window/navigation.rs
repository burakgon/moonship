//! The list and the strip answer their own presses, whatever the card
//! shows. A live terminal can refresh, resize or disconnect in the middle
//! of a click.
use super::*;
use crate::app::sidebar::Action;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Spot {
    pub terminal: u32,
    pub document: Option<u64>,
}

/// What in the list or the strip is pressed, until it is let go of there.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Held {
    List(Action),
    Button(Button),
}

impl Viewer {
    /// Record the result of a gesture, once both the terminal and the
    /// document have settled. Parking an editor on mouse-down must not
    /// insert a visit to the covered terminal behind it.
    pub(super) fn remember_location(&mut self) {
        let document = self.active_document();
        if !self.pressing()
            && !self.tool_in_front()
            && self.files.as_ref().is_none_or(|f| f.path().is_some())
            && let Some(terminal) = self.bar.as_ref().and_then(Bar::selection)
        {
            self.trail.visit(Spot { terminal, document });
        }
    }

    pub(super) fn restore_workspace(&mut self, view: View, id: u32) {
        if let Some(key) = self.trail.recent(|s| s.terminal == id).and_then(|s| s.document) {
            self.show_document(view,key);
        }
    }

    pub(super) fn navigate(&mut self, view: View, by: isize) {
        while let Some(spot) = self.trail.step(by) {
            let Some(bar) = &self.bar else { return };
            if !bar.has_terminal(spot.terminal) || !self.reachable(spot) {
                continue;
            }
            self.park_editor();
            self.look_at(view, spot.terminal);
            if let Some(key) = spot.document {
                self.show_document(view,key);
            }
            break;
        }
    }

    pub(super) fn main_workspace(&self) -> Rect {
        self.bar.as_ref().map(Bar::main_area).unwrap_or(Rect {
            x: 0,
            y: 0,
            width: self.size.0 as i32,
            height: self.size.1 as i32,
        })
    }

    /// Whether a button, a row or an edge is held down.
    pub(super) fn pressing(&self) -> bool {
        self.pressed.is_some()
            || self.held.is_some()
            || self.bar.as_ref().is_some_and(Bar::dragging)
    }

    /// Whether something is in front that goes away again: a card,
    /// a question, the page new work is written on. A file or a review is a
    /// place of its own.
    pub(super) fn tool_in_front(&self) -> bool {
        self.starting.writing() || self.card_in_front()
    }

    /// Whether a card or a question is over the window: the page new work
    /// is written on leaves the Sidebar and the strip beside it.
    fn card_in_front(&self) -> bool {
        self.starting.choosing()
            || self.pull_request.is_some()
            || self.computers.is_some()
            || self.screen.is_some()
            || self.finding.is_some()
            || self.agent_picker.is_some()
            || self.agents_card.is_some()
            || self.tasks_page.is_some()
            || self.issues_page.is_some()
            || self.pulls_page.is_some()
            || self.projects_page.is_some()
            || self.renaming.is_some()
            || self.hooking.is_some()
            || self.notes.is_some()
            || self.confirmation.is_some()
            || self.welcome_in_front()
            || self.browser_card_open()
    }

    pub(super) fn has_dialog(&self) -> bool {
        self.tool_in_front() || self.changes.is_some() || self.files.is_some()
    }

    /// Whether the list and the strip are out of reach: behind a card, or
    /// while a document has something to be decided first.
    pub(super) fn blocking_dialog(&self) -> bool {
        self.tool_in_front()
            || self.files.as_ref().is_some_and(|file| !file.can_switch())
            || self.changes.as_ref().is_some_and(|changes| !changes.can_switch())
    }

    /// Whether an event is for the window rather than for what a Terminal
    /// shows, whose size stays with whoever works in it.
    pub(super) fn navigating(&self, event: &Event) -> bool {
        if self.has_dialog() {
            return true;
        }
        match event {
            Event::Mouse(m) => {
                self.held.is_some()
                    || self.bar.as_ref().is_some_and(|bar| {
                        bar.list_action_at(m.x, m.y).is_some()
                            || bar.button_at(m.x, m.y).is_some_and(|button| !matches!(button, Button::Close(_)))
                    })
            }
            // The wheel turns the list, the files or a Terminal.
            Event::Scroll(s) => !matches!(self.target(s.x, s.y), Some(Pressed::Pane(_))),
            Event::Command(n) => matches!(
                Command::numbered(*n),
                Some(
                    Command::WhatsNew
                        | Command::CheckForUpdates
                        | Command::OpenFolder
                        | Command::AddProject
                        | Command::Projects
                        | Command::Agents
                        | Command::CleanUpWorkspaces
                        | Command::Settings
                        | Command::Review
                        | Command::NewWorkspace
                        | Command::NewTempProject
                        | Command::DevelopmentServers
                        | Command::Computers
                        | Command::Commands
                        | Command::GoToTerminal
                        | Command::PairPhone
                )
            ),
            _ => false,
        }
    }

    /// The list, the strip's buttons and the choice between the panel's
    /// sides: before anything the card shows gets the event.
    pub(super) fn chrome_input(&mut self, view: View, event: &Event) -> bool {
        let blocked = if self.starting.writing() { self.card_in_front() } else { self.blocking_dialog() };
        if matches!(event, Event::Focus(false) | Event::Resized { .. } | Event::Command(_)) || blocked {
            self.held = None;
            return false;
        }
        let Event::Mouse(m) = event else { return false };
        let Some(bar) = &mut self.bar else { return false };
        let hit = bar.list_action_at(m.x, m.y).map(Held::List).or_else(|| bar.button_at(m.x, m.y).map(Held::Button));
        // With its modifier held, the "+" of a computer opens a temp
        // project: so until the button is let go, whenever the key is.
        let all = modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION | modifiers::SHIFT;
        let temp = m.modifiers & all == Bar::temp_modifier() || m.kind == MouseKind::Up && matches!(self.held, Some(Held::List(Action::Temp(_))));
        let hit = bar.temp_press(m.x, m.y, temp && m.button == 0).map(Held::List).or(hit);
        // A second click on a temp project's name opens it in place.
        let named = (m.kind == MouseKind::Up && m.button == 0 && m.clicks == 2).then(|| bar.temp_name_at(m.x, m.y)).flatten();
        let left = m.button == 0 && !(cfg!(target_os = "macos") && m.modifiers & modifiers::CONTROL != 0);
        match m.kind {
            MouseKind::Moved => {
                self.held = None;
                if hit.is_none() || self.pressed.is_some() {
                    return false;
                }
                self.hover(view, m.x, m.y, m.modifiers);
                self.point_bar(view, m.x, m.y);
                self.explorer.forget_pointer();
                native::set_pointer(Pointer::Link);
                true
            }
            MouseKind::Down => {
                self.held = None;
                // Beside the list that lies over a narrow window, a press
                // puts it away and does nothing else.
                if bar.peeking() && !bar.owns(m.x) {
                    bar.peek(false);
                    view.request_frame();
                    return true;
                }
                if bar.panel_over().is_some() && !bar.panel_covers(m.x) {
                    bar.peek_panel(false);
                    self.place();
                    view.request_frame();
                    return true;
                }
                if !left {
                    let on_chrome = hit.is_some() || bar.owns(m.x) || bar.tab_at(m.x, m.y).is_some() || bar.document_at(m.x, m.y).is_some();
                    return on_chrome && (self.context_menu(view, m.x, m.y, m.modifiers) || hit.is_some());
                }
                if let Some(Held::Button(button)) = hit
                    && self.press_menu(view, button)
                {
                    return true;
                }
                if hit.is_none() {
                    return false;
                }
                self.pressed = None;
                self.context = None;
                self.held = hit;
                self.point_bar(view, m.x, m.y);
                true
            }
            MouseKind::Up => {
                let Some(held) = self.held.take() else { return false };
                // The second click of a double click does nothing more:
                // where the first one's was, something else may be now.
                if left && m.clicks <= 1 && hit.as_ref() == Some(&held) {
                    // Until the pointer moves, what slides under it stays
                    // as it is.
                    self.forget_pointer(view);
                    match held {
                        Held::List(action) => self.list_action(view, action),
                        Held::Button(button) => self.use_button(view, button, (m.x, m.y)),
                    }
                } else if let Some(id) = named {
                    self.rename_workspace(view, id);
                }
                true
            }
            MouseKind::Dragged => self.held.is_some(),
        }
    }

    fn use_button(&mut self, view: View, button: Button, at: (f64, f64)) {
        let command = match button {
            Button::Sidebar => Command::ToggleSidebar,
            Button::Panel => Command::ToggleInspector,
            Button::NewWorkspace => Command::NewWorkspace,
            Button::OpenFolder => Command::OpenFolder,
            Button::Split if self.split_document(view, at) => return,
            Button::Split => Command::NewPaneRight,
            Button::Section(panel) => return self.show_panel(view, panel),
            Button::Form(chat) if self.starting.writing() => return self.new_work_form(view, chat),
            Button::Form(chat) => {
                if let Some(id) = self.bar.as_ref().and_then(Bar::selection) {
                    self.show_form(view, id, chat);
                }
                return;
            }
            Button::Close(id) => return self.close(view, id),
            Button::Add | Button::More | Button::PageMenu(_) | Button::PageErrors(_) => return,
            Button::PageSound(_) => return self.press_page_mark(view, button),
            Button::Run => return self.run_button(view),
            Button::OpenIn => return self.open_in_button(view),
            Button::Actions | Button::Editors | Button::Folded => return,
        };
        self.handle(view, Event::Command(command as isize));
    }

    /// Shows one side of the panel.
    pub(super) fn show_panel(&mut self, view: View, panel: sidebar::Panel) {
        let Some(bar) = &mut self.bar else { return };
        bar.panel = panel;
        if bar.panel().is_none() {
            self.toggle_panel(view);
        }
        view.request_frame();
    }

    /// Where there is no room for it beside the card, it comes over it and
    /// goes again. Only the other is a choice to remember.
    pub(super) fn toggle_panel(&mut self, view: View) {
        let Some(bar) = &mut self.bar else { return };
        if bar.panel_fits() {
            let open = bar.panel().is_none();
            self.decide_panel(open);
        } else {
            let shown = bar.panel_over().is_some();
            bar.peek_panel(!shown);
        }
        self.place();
        view.request_frame();
    }

    /// The user wants the panel, or not. From then on no rule decides it.
    pub(super) fn decide_panel(&mut self, open: bool) {
        if let Some(bar) = &mut self.bar
            && bar.panel_open.replace(open) != Some(open)
            && !self.control
        {
            native::remember(PANEL_HIDDEN, !open);
            native::remember(PANEL_OPEN, open);
        }
    }

    /// What the line above the list's foot says in full: an update, or what
    /// is new. A word about the last workspace was read.
    pub(super) fn open_notice(&mut self, view: View) {
        use crate::app::sidebar::Notice;
        match self.bar.as_ref().and_then(Bar::notice).map(|(.., notice)| notice) {
            Some(Notice::Word) => {
                if let Some(bar) = &mut self.bar {
                    bar.word = None;
                }
            }
            Some(Notice::Update) => self.open_version(view),
            Some(Notice::News) => self.show_notes(view, false),
            None => {}
        }
    }
}

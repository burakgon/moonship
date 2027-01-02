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

/// Where the person is in a window: what is in front of it, and what over
/// or beside that has the keys. A card goes away again, and is no place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Standing {
    front: Option<u32>,
    document: Option<u64>,
    /// New work, Scheduled Tasks, Pull Requests, a project's actions.
    pages: [bool; 4],
    panel: bool,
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
            && !self.starting.writing()
            && !self.tool_in_front()
            && self.files.as_ref().is_none_or(|f| f.path().is_some())
            && let Some(terminal) = self.bar.as_ref().and_then(Bar::selection)
        {
            self.trail.visit(Spot { terminal, document });
            self.tell_recent();
        }
    }

    pub(super) fn standing(&self) -> Standing {
        Standing {
            front: self.bar.as_ref().and_then(Bar::selection),
            document: self.active_document(),
            pages: [self.starting.writing(), self.tasks_page.is_some(), self.pulls_page.is_some(), self.desk.page.is_some()],
            panel: self.keys_beside(),
        }
    }

    /// Whether the person is still where they were, and on the way nowhere
    /// else: only then may what was asked for there take the front.
    pub(super) fn stands_still(&self, view: View, at: Standing) -> bool {
        self.standing() == at && !self.front_on_its_way() && windows::in_front().is_none_or(|front| front == view)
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
            return;
        }
        self.does_not_fit(view, if by < 0 { Command::NavigateBack } else { Command::NavigateForward });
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

    /// Esc while the pointer holds a tab, an edge, a button or something of
    /// the list, or while the list or the panel lies over a narrow window: a
    /// tab and an edge go back to where they were, a button is not pressed,
    /// and the list or the panel goes away. Whether there was any of these: what is behind them has no
    /// Esc then, which stops an agent or refuses what it asks.
    pub(super) fn let_go(&mut self, view: View) -> bool {
        let Some(bar) = &mut self.bar else { return false };
        self.carried_row = None;
        let mut had = bar.cancel_drag() | self.held.take().is_some();
        match self.pressed {
            Some(Pressed::Edge { width, right, .. }) => {
                had = true;
                if right {
                    bar.resize_panel(width);
                } else if bar.width() != width {
                    bar.set_width(width);
                }
            }
            Some(Pressed::Divider(divider)) => {
                had = true;
                let _ = self.requests.send((divider.back(), None));
            }
            Some(Pressed::BrowserDivider(slot)) => {
                had = true;
                let Rect { x, y, width, height } = slot.divider;
                bar.resize_browser(slot, Some((f64::from(x) + f64::from(width) / 2., f64::from(y) + f64::from(height) / 2.)));
            }
            Some(Pressed::Tab { .. }) => had = true,
            _ => {}
        }
        if had {
            self.pressed = None;
        } else if self.renaming.is_none() {
            // A name being written in the list has Esc first.
            had = bar.peek(false) || bar.peek_panel(false);
        }
        if had {
            self.place();
            view.request_frame();
        }
        had
    }

    /// Whether something is in front that goes away again: a card,
    /// a question, the page new work is written on. A file or a review is a
    /// place of its own.
    pub(super) fn tool_in_front(&self) -> bool {
        self.writes() || self.card_in_front()
    }

    /// Whether a card or a question is over the window: the page new work
    /// is written on leaves the Sidebar and the strip beside it.
    pub(super) fn card_in_front(&self) -> bool {
        self.starting.choosing()
            || self.pull_request.is_some()
            || self.computers.is_some()
            || self.screen.is_some()
            || self.finding.is_some()
            || self.recents.card.is_some()
            || self.agent_picker.is_some()
            || self.agents_card.is_some()
            || self.projects_page.is_some()
            || self.renaming.is_some()
            || self.setting_up.is_some()
            || self.notes.is_some()
            || self.tidying.sheet()
            || self.confirmation.is_some()
            || self.welcome_in_front()
            || self.browser_card_open()
    }

    pub(super) fn has_dialog(&self) -> bool {
        self.starting.writing() || self.card_in_front() || self.middle_open() || self.changes.is_some() || self.files.is_some()
    }

    /// Whether what a Terminal shows is out of reach: behind the page new
    /// work is written on, or with the list and the strip.
    pub(super) fn blocking_dialog(&self) -> bool {
        self.writes() || self.chrome_blocked()
    }

    /// Whether the list, the strip and the panel are out of reach: behind a
    /// card, or while a document has something to be decided first.
    pub(super) fn chrome_blocked(&self) -> bool {
        self.card_in_front()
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
                        | Command::AddRepository
                        | Command::Projects
                        | Command::Agents
                        | Command::CleanUpWorkspaces
                        | Command::Settings
                        | Command::Review
                        | Command::Devices
                        | Command::NewWorkspace
                        | Command::NewWorkWithoutProject
                        | Command::NewHomeTerminal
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

    /// Beside the list, or the panel, that lies over a narrow window, a
    /// press puts it away and does nothing else.
    fn puts_away(&mut self, view: View, x: f64) -> bool {
        let Some(bar) = &mut self.bar else { return false };
        if bar.peeking() && !bar.owns(x) {
            bar.peek(false);
        } else if bar.panel_over().is_some() && !bar.panel_covers(x) {
            bar.peek_panel(false);
            self.place();
        } else {
            return false;
        }
        view.request_frame();
        true
    }

    /// The same over a page in the middle, and so does Escape.
    pub(super) fn over_middle_input(&mut self, view: View, event: &Event) -> bool {
        if !self.middle_open() || !self.bar.as_ref().is_some_and(Bar::peeking) {
            return false;
        }
        match event {
            Event::Mouse(m) if m.kind == MouseKind::Down => self.puts_away(view, m.x),
            Event::Key(key) if key.kind == Some(KeyKind::Down) && key.code == ESCAPE && !key.composing => self.let_go(view),
            _ => false,
        }
    }

    /// The same over the page new work is written on, which is given a press
    /// before the window is: one meant for the list's way back is no press
    /// on Start.
    pub(super) fn over_page_input(&mut self, view: View, event: &Event) -> bool {
        matches!(event, Event::Mouse(m) if m.kind == MouseKind::Down && self.starting.writing() && !self.card_in_front() && self.puts_away(view, m.x))
    }

    /// While somebody uses the window its list stays as it stands: a key, a
    /// press, a scroll and the pointer that moves hold it, each for an hour.
    pub(super) fn hold_list(&mut self, view: View, event: &Event) {
        let aims = match event {
            Event::Mouse(m) => m.kind == MouseKind::Down,
            Event::Key(_) | Event::Text(_) | Event::Paste(_) | Event::Scroll(_) | Event::Pinch(_) | Event::Drop { .. } | Event::Command(_) => false,
            _ => return,
        };
        if self.bar.as_mut().is_some_and(|bar| bar.touch(aims)) {
            view.request_frame();
        }
    }

    /// The list, the strip's buttons and the choice between the panel's
    /// sides: before anything the card shows gets the event.
    pub(super) fn chrome_input(&mut self, view: View, event: &Event) -> bool {
        if matches!(event, Event::Focus(false) | Event::Resized { .. } | Event::Command(_)) || self.chrome_blocked() {
            (self.held, self.carried_row) = (None, None);
            return false;
        }
        let Event::Mouse(m) = event else { return false };
        let Some(bar) = &mut self.bar else { return false };
        let hit = bar.list_action_at(m.x, m.y).map(Held::List).or_else(|| bar.button_at(m.x, m.y).map(Held::Button));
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
                // Another button while a tab, an edge or a divider is held
                // ends that too: the menu it shows has the release of both.
                if !left && matches!(self.pressed, Some(Pressed::Tab { .. } | Pressed::Edge { .. } | Pressed::Divider(_) | Pressed::BrowserDivider(_))) {
                    self.let_go(view);
                }
                if self.puts_away(view, m.x) {
                    return true;
                }
                let Some(bar) = &mut self.bar else { return false };
                // A right or a middle press on the strip's empty room does
                // what the desktop says for a title bar (Linux).
                #[cfg(target_os = "linux")]
                if !left && bar.frame.is_some() && hit.is_none() && bar.moves_window(m.x, m.y) && view.title_bar_press(m.button) {
                    return true;
                }
                if !left {
                    let on_chrome = hit.is_some() || bar.owns(m.x) || bar.tab_at(m.x, m.y).is_some() || bar.browser_at(m.x, m.y).is_some() || bar.document_at(m.x, m.y).is_some();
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
                if matches!(hit, Some(Held::List(_))) {
                    self.carry_row((m.x, m.y));
                }
                self.held = hit;
                self.point_bar(view, m.x, m.y);
                true
            }
            MouseKind::Up => {
                let Some(held) = self.held.take() else { return false };
                if self.drop_row(view, (m.x, m.y)) {
                    return true;
                }
                // The second click of a double click does nothing more:
                // where the first one's was, something else may be now.
                if left && m.clicks <= 1 && hit.as_ref() == Some(&held) {
                    // Until the pointer moves, what slides under it stays
                    // as it is.
                    self.forget_pointer(view);
                    match held {
                        Held::List(action) => self.list_action(view, action),
                        Held::Button(button) => self.use_button(view, button),
                    }
                }
                true
            }
            MouseKind::Dragged => {
                let held = self.held.is_some();
                if held {
                    self.carry_on_row(view, (m.x, m.y));
                }
                held
            }
        }
    }

    fn use_button(&mut self, view: View, button: Button) {
        let command = match button {
            Button::Sidebar => Command::ToggleSidebar,
            Button::Panel => Command::ToggleInspector,
            Button::NewWorkspace => Command::NewWorkspace,
            Button::OpenFolder => Command::OpenFolder,
            Button::CloseWindow => Command::CloseWindow,
            Button::AskAgain => return self.list_action(view, Action::AskAgain(self.connection.name().to_owned())),
            Button::AsBefore => return self.open_as_before(view),
            Button::Details => return self.copy_details(view),
            Button::Recover(new) => return self.recover_projects(view, self.connection.name().to_owned(), new),
            Button::Unzoom => Command::ZoomPane,
            Button::Section(panel) => return self.show_panel(view, panel),
            Button::Form(chat) => {
                if let Some(id) = self.bar.as_ref().and_then(Bar::selection) {
                    self.show_form(view, id, chat);
                }
                return;
            }
            Button::Turn | Button::TurnBack => {
                match self.bar.as_ref().and_then(Bar::turns) {
                    Some((id, Some(folder))) => self.turn_into_project(view, id, Some(folder)),
                    Some((id, None)) => self.turn_back(view, id),
                    None => {}
                }
                return;
            }
            Button::Close(id) => return self.close(view, id),
            Button::Add | Button::More | Button::BrowserMore | Button::PageMenu(_) | Button::PageProfile(_) | Button::PageErrors(_) => return,
            Button::PageSound(_) | Button::PageSend(_) | Button::PageDone(_) => return self.press_page_mark(view, button),
            Button::PageLook(key) => return self.switch_page_look(view, key),
            Button::PageReach(_) => return self.reach_again(view),
            Button::BrowserNew => Command::BrowserTab,
            Button::BrowserBeside => {
                let beside = self.bar.as_ref().is_some_and(Bar::browser_is_beside);
                return self.stand_browser(view, !beside, None);
            }
            Button::BrowserFill | Button::BrowserBack => {
                if let Some(key) = self.bar.as_ref().and_then(Bar::page_of_tab) {
                    self.fill_window(view, key);
                }
                return;
            }
            Button::BrowserClose => return self.close_browser(view),
            Button::Run => return self.run_button(view),
            Button::OpenIn => return self.open_in_button(view),
            Button::OwnName | Button::Actions | Button::Editors | Button::Folded => return,
            // `frame_input` answers for them, before anything else.
            Button::MainMenu | Button::Window(_) => return,
        };
        self.handle(view, Event::Command(command as isize));
    }

    /// The primary menu's button and the window's own, where Moonship's
    /// strip is the window's top (Linux): before anything else, as a title
    /// bar's are, also while a card or a dialog stands open. The menu opens
    /// as its button is pressed; a window button acts where it is let go of.
    #[cfg(target_os = "linux")]
    pub(super) fn frame_input(&mut self, view: View, event: &Event) -> bool {
        let Event::Mouse(m) = event else { return false };
        let Some(bar) = &mut self.bar else { return false };
        let held = bar.pressed.get().filter(|button| matches!(button, Button::MainMenu | Button::Window(_)));
        let at = bar.button_at(m.x, m.y).filter(|button| matches!(button, Button::MainMenu | Button::Window(_)));
        match m.kind {
            MouseKind::Moved => {
                if (at.is_some() || bar.pointing_at_frame()) && bar.point_at(Some((m.x, m.y))) {
                    view.tool_tip(bar.tip().as_deref());
                    view.request_frame();
                }
                false
            }
            MouseKind::Down => {
                let Some(button) = at.filter(|_| m.button == 0) else { return false };
                // The menu opens, and the press goes on: a card or a
                // popover open puts itself away as at any press outside it.
                if button == Button::MainMenu {
                    view.open_main_menu();
                    return false;
                }
                bar.pressed.set(Some(button));
                view.tool_tip(None);
                view.request_frame();
                true
            }
            MouseKind::Dragged => held.is_some(),
            MouseKind::Up => {
                let Some(button) = held else { return false };
                bar.pressed.set(None);
                view.request_frame();
                if at == Some(button) {
                    match button {
                        Button::Window(sidebar::Control::Minimize) => view.minimize(),
                        Button::Window(sidebar::Control::Maximize) => view.toggle_maximize(),
                        Button::Window(sidebar::Control::Close) => view.close_window(),
                        _ => {}
                    }
                }
                true
            }
        }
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
        // Beside a page that fills the window it comes back with the rest.
        if self.unfill(view) && self.bar.as_ref().is_some_and(|bar| bar.panel().is_some()) {
            return;
        }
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

    /// The user wants the panel, or not. From then on no rule decides it,
    /// but on the page new work is written on, which begins without it.
    pub(super) fn decide_panel(&mut self, open: bool) {
        if let Some(bar) = &mut self.bar
            && bar.open_panel(open)
            && !self.control
            && self.role != Role::Own
        {
            native::remember(PANEL_HIDDEN, !open);
            native::remember(PANEL_OPEN, open);
        }
    }

    /// What the line above the list's foot says in full: the question about
    /// Terminals of another login, an update, or what is new. A word about
    /// the last workspace was read.
    pub(super) fn open_notice(&mut self, view: View) {
        use crate::app::sidebar::Notice;
        match self.bar.as_ref().and_then(Bar::notice).map(|(.., notice)| notice) {
            Some(Notice::Word) => {
                if let Some(bar) = &mut self.bar {
                    bar.word = None;
                }
            }
            Some(Notice::Again) => self.look_again(view),
            Some(Notice::Update) => self.open_version(view),
            Some(Notice::News) => self.show_notes(view, false),
            None => {}
        }
    }
}

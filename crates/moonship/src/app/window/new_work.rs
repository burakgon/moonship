//! The page new work is written on, as the window has it: the ground of the
//! Main area while it is there, in place of the Terminals. The list, the
//! strip and the panel beside it are its project's. A file, a diff or a pull
//! request of that project opens in front of it, as in front of a Terminal,
//! and the page is there again once that is closed.
use super::*;
use crate::app::menus::Reach;

impl Viewer {
    /// Whether something of its project is in front of the page.
    fn page_covered(&self) -> bool {
        self.files.is_some() || self.changes.is_some() || self.pull_page.is_some()
    }

    /// Whether the Main area shows the page: new work is written, and
    /// nothing of its project is in front of it.
    pub(super) fn writes(&self) -> bool {
        self.starting.writing() && !self.page_covered()
    }

    /// Tells the bar which page is in the Main area: the list, the strip and
    /// the panel are its project's then.
    pub(super) fn tell_page(&mut self, view: View) {
        let Some(bar) = &self.bar else { return };
        // Behind the page of a conversation all of that is still the
        // conversation's.
        let card = self.starting.card().filter(|card| card.turns().is_none() && card.connection.same(&self.connection));
        let page = card.map(|card| sidebar::Page { of: card.row(bar), behind: self.page_covered() });
        if let Some(bar) = &mut self.bar
            && bar.show_new_work(page)
        {
            self.place();
            view.request_frame();
        }
    }

    /// The page comes in front of what its project had there, the keys in
    /// its words.
    pub(super) fn write_on(&mut self, view: View) {
        self.park_editor();
        self.leave_document();
        self.shipping.let_go();
        self.explorer.focused = false;
        self.starting.write_again();
        view.request_frame();
    }

    /// The page gives way to a Terminal, or to a tab of the browser: what is
    /// written on it stays for the next time.
    pub(super) fn page_gives_way(&mut self, view: View) {
        if self.starting.writing() {
            self.put_card_away(view);
        }
    }

    /// A Terminal in the project's own folder, or in the work's that was
    /// chosen on the page, in place of the page.
    pub(super) fn tab_from_page(&mut self, view: View) {
        let Some(id) = self.bar.as_ref().and_then(Bar::tabs_go_to).map(|ws| ws.id.clone()) else {
            self.page_gives_way(view);
            return self.handle(view, Event::Command(Command::NewTerminal as isize));
        };
        self.page_gives_way(view);
        self.set_aside();
        self.open_workspace_tab(view, id);
    }

    /// The tab after the page's, or before it, or after that of what is in
    /// front of it: the project's Terminals, its files, the pages of its
    /// browser, the page.
    fn step_from_page(&mut self, view: View, by: isize) {
        let Some(bar) = &self.bar else { return };
        let turn = bar.in_turn();
        let file = bar.open_documents().iter().find(|document| document.active).map(|document| Tab::File(document.key));
        let at = file.and_then(|file| turn.iter().position(|tab| *tab == file)).unwrap_or(turn.len());
        let next = (at as isize + by).rem_euclid(turn.len() as isize + 1) as usize;
        match turn.get(next) {
            None => self.write_on(view),
            Some(Tab::Panes(ids)) => self.look_at(view, ids[0]),
            Some(&Tab::File(key)) => self.show_document(view, key),
        }
    }

    /// A command while the page is there, whatever of its project is in
    /// front of it: what opens or shows another tab of the project goes from
    /// here, and what the window around it does leaves it where it is.
    /// Whether that is done, or left to the window; none for the page's own.
    pub(super) fn page_command(&mut self, view: View, command: Command) -> Option<bool> {
        match command {
            // Its own tab is in front behind the page of a conversation: from
            // there they go on.
            Command::NewTerminal | Command::NextTerminal | Command::PreviousTerminal | Command::NewTabCard if self.starting.turns() => return None,
            Command::NewTerminal => self.tab_from_page(view),
            Command::NextTerminal => self.step_from_page(view, 1),
            Command::PreviousTerminal => self.step_from_page(view, -1),
            // What a new tab can be is asked under the strip's "+".
            Command::NewTabCard if self.bar.as_ref().is_some_and(|bar| bar.tabs_go_to().is_some()) => return Some(false),
            Command::ToggleSidebar | Command::ToggleInspector | Command::Review | Command::Devices => return Some(false),
            // The project it is written for is what these are about.
            Command::OpenInNewWindow | Command::OpenInMainWindow | Command::CloseWindow | Command::MainWindow => return Some(false),
            Command::NewFile | Command::NewFolder | Command::ShowHiddenFiles | Command::CollapseFolders if self.files_shown() => return Some(false),
            _ => return None,
        }
        Some(true)
    }

    /// Whether the panel shows the project's files.
    fn files_shown(&self) -> bool {
        self.bar.as_ref().is_some_and(|bar| bar.panel == sidebar::Panel::Files && bar.panel_area().is_some())
    }

    /// An event while something of the project is in front of the page: it is
    /// for that, but for the commands that lead to the page or away from it.
    pub(super) fn before_page(&mut self, view: View, event: &Event) -> bool {
        let Event::Command(number) = event else { return false };
        let Some(command) = Command::numbered(*number).filter(|_| !self.chrome_blocked()) else { return false };
        if command == Command::NewWorkspace {
            if self.starting.turns() {
                self.new_selected_workspace(view);
            } else {
                self.write_on(view);
            }
            return true;
        }
        if command == Command::NewWorkWithoutProject {
            self.new_work_of_none(view);
            return true;
        }
        if let Some(done) = self.page_command(view, command) {
            return done;
        }
        if matches!(command.reach(), Reach::Front | Reach::Terminal) {
            self.put_card_away(view);
        }
        false
    }

    /// Whether an event beside the page's own is the panel's: the pointer is
    /// over it, or it has the keys.
    pub(super) fn for_panel(&self, event: &Event) -> bool {
        match event {
            Event::Mouse(mouse) if matches!(mouse.kind, MouseKind::Dragged | MouseKind::Up) => self.devices_hold(),
            Event::Mouse(mouse) => self.over_panel(mouse.x, mouse.y),
            Event::Scroll(scroll) => self.over_panel(scroll.x, scroll.y),
            Event::Pinch(pinch) => self.devices_area().is_some() && self.over_panel(pinch.x, pinch.y),
            Event::Drop { x, y, .. } => self.devices_area().is_some() && self.over_panel(*x, *y),
            Event::Picture(_) => self.devices_have_keys(),
            Event::Key(_) | Event::Text(_) | Event::Paste(_) | Event::Marked { .. } | Event::Copy => self.panel_has_keys(),
            Event::Command(number) => self.panel_has_keys() && Command::numbered(*number).is_some_and(|command| command.reach() == Reach::Document && !matches!(command, Command::CloseTerminal | Command::Quit)),
            _ => false,
        }
    }

    fn over_panel(&self, x: f64, y: f64) -> bool {
        self.bar.as_ref().is_some_and(|bar| bar.panel_area().is_some_and(|panel| panel.contains(x, y)) && !bar.owns(x))
    }

    /// A press on the page takes the keys from the panel beside it. Whether
    /// the panel had the press, as its open search does.
    pub(super) fn page_takes_keys(&mut self, view: View, event: &Event) -> bool {
        if !self.panel_has_keys() {
            return false;
        }
        let taken = self.tree_search_input(view, event) || self.shipping_input(view, event);
        self.shipping.let_go();
        self.explorer.focused = false;
        self.devices_let_go();
        view.request_frame();
        taken
    }

    /// Whether an event ends at the page: nothing typed, and no command for
    /// what is shown, goes on to the Terminals behind it.
    pub(super) fn ends_at_page(&mut self, view: View, event: &Event) -> bool {
        if !self.starting.writing() || self.card_in_front() {
            return false;
        }
        match event {
            Event::Key(key) => {
                if key.kind == Some(KeyKind::Down) && key.code == ESCAPE && !key.composing {
                    self.let_go(view);
                }
                true
            }
            Event::Copy => {
                self.copy_told(view, event);
                true
            }
            Event::Text(_) | Event::Paste(_) | Event::Picture(_) | Event::Marked { .. } | Event::Drop { .. } => true,
            Event::Command(number) => Command::numbered(*number).is_some_and(|command| matches!(command.reach(), Reach::Document | Reach::Behind) && command != Command::Quit),
            _ => false,
        }
    }
}

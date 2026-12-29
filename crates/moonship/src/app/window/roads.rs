//! Where a press goes that is not for the window it was in. A workspace is
//! in one window, and what is of all of Moonship is in the main one: so what
//! a person asks for here can be another window's to show. That one comes
//! forward and does what the same press does there. This one stays as it
//! is; only what was open to choose in goes.
use super::menu::Offer;
use super::*;
use crate::app::conversations::Conversation;
use crate::app::sidebar::{Action, Holds};
use crate::app::windows::Word;
use crate::notifications::Read;

/// Whether a command opens what is of all of Moonship, and if so, whether
/// it is the computer in front that this tells of.
fn of_moonship(command: Command) -> Option<bool> {
    use Command::*;
    match command {
        Settings | Shortcuts | CheckForUpdates | WhatsNew | Computers | PairPhone | Welcome | SetUpAgents | BrowserProfiles | NotificationSettings | OpenFolder => Some(false),
        Agents | Projects | CleanUpWorkspaces | PullRequests | ScheduledTasks | NewScheduledTask | Notifications | ArchivedWorkspaces => Some(true),
        _ => None,
    }
}

impl Viewer {
    /// The window that holds this of a computer, where that is another one.
    /// One of its own knows its own computer alone.
    fn another(&self, computer: &str, holds: &Holds) -> Option<View> {
        let here = self.bar.as_ref()?.window_holds() == holds && (self.main() || self.connection.name() == computer);
        if here { None } else { windows::with(computer, holds) }
    }

    /// The other window that has what a press in a list is for: a workspace,
    /// a tab, or the page new work of a project is written on.
    fn window_for(&self, action: &Action) -> Option<View> {
        let computer = match action {
            // Work on its way and what a list says of itself are of the
            // window that began and said it. New work goes to the window of
            // its project as its page opens.
            Action::Starting(_) | Action::Notice | Action::Others | Action::OthersAway | Action::New => return None,
            action => self.computer_of(action),
        };
        let Some(bar) = self.list_named(computer) else { return self.another(computer, &Holds::Everything) };
        // What a list of its own has yet to hear of was led to it.
        let told = match action {
            Action::Open { workspace, .. } | Action::Work { workspace, .. } => bar.projects.row_of(workspace).is_some(),
            Action::Agent { terminal, .. } | Action::Helper { terminal, .. } | Action::Project { terminal: Some(terminal), .. } => bar.window_with(*terminal).is_some(),
            _ => true,
        };
        if !told && !self.main() {
            return None;
        }
        self.another(computer, bar.leads_to(action))
    }

    /// The computer a press in a list is about.
    fn computer_of<'a>(&'a self, action: &'a Action) -> &'a str {
        match action {
            Action::Open { computer, .. }
            | Action::Work { computer, .. }
            | Action::Project { computer, .. }
            | Action::Coming { computer, .. }
            | Action::Add { computer, .. }
            | Action::Temp(computer)
            | Action::Agent { computer, .. }
            | Action::Helper { computer, .. } => computer,
            _ => self.connection.name(),
        }
    }

    /// The other window a workspace is in, by its id or that of one of its
    /// repositories.
    pub(super) fn window_of(&self, computer: &str, workspace: &str) -> Option<View> {
        self.window_for(&Action::Open { computer: computer.to_owned(), workspace: workspace.to_owned(), terminal: None })
    }

    /// The other window a Terminal or a Helper is in.
    pub(super) fn window_with(&self, computer: &str, terminal: u32) -> Option<View> {
        self.window_for(&Action::Helper { computer: computer.to_owned(), terminal })
    }

    /// The other window new work is written in, by the workspace its page is
    /// made from.
    pub(super) fn window_of_page(&self, workspace: &str) -> Option<View> {
        self.window_for(&Action::Work { computer: self.connection.name().to_owned(), workspace: workspace.to_owned() })
    }

    /// The other window a conversation goes on in: that of its tab, else of
    /// the folder it was had in.
    pub(super) fn window_of_conversation(&self, route: &Connection, conversation: &Conversation) -> Option<View> {
        let computer = route.name();
        match conversation.terminal {
            Some(terminal) => self.window_with(computer, terminal),
            None => match self.list_named(computer) {
                Some(bar) => self.window_of(computer, &bar.projects.holding(&conversation.folder)?.id),
                None => self.another(computer, &Holds::Everything),
            },
        }
    }

    /// The other window that has what a notification of a computer tells of:
    /// its Terminal while that is open, else its workspace.
    pub(super) fn window_told(&self, computer: &str, notice: &Read) -> Option<View> {
        match self.list_named(computer)?.has_terminal(notice.terminal) {
            true => self.window_with(computer, notice.terminal),
            false => self.window_of(computer, &notice.workspace),
        }
    }

    /// Has another window do what was pressed here, about a computer: it
    /// makes room for that and comes forward.
    pub(super) fn lead(&mut self, view: View, there: View, computer: &str, press: impl FnOnce(&mut Viewer, View) + 'static) {
        self.has_chosen(view);
        self.pass(view, there, computer, press);
    }

    fn pass(&mut self, view: View, there: View, computer: &str, press: impl FnOnce(&mut Viewer, View) + 'static) {
        let computer = computer.to_owned();
        match windows::tell(there, Word::Do(Box::new(move |there, view| there.led(view, Some(&computer), press)))) {
            Ok(()) => windows::bring_forward(there, self.control),
            // It closed in the moment between: that is done here then.
            Err(Word::Do(press)) => press(self, view),
            Err(_) => {}
        }
    }

    /// Has the main window open what is of all of Moonship, with the
    /// computer in front here where it is `told` by that. What stood there
    /// is there again once that ends.
    pub(super) fn have_main(&mut self, view: View, told: bool, open: impl FnOnce(&mut Viewer, View) + 'static) {
        self.has_chosen(view);
        let computer = told.then(|| self.connection.name().to_owned());
        windows::tell_main(Word::Do(Box::new(move |main, view| main.led(view, computer.as_deref(), open))));
        self.show_main(view);
    }

    fn led(&mut self, view: View, computer: Option<&str>, press: impl FnOnce(&mut Viewer, View)) {
        // The one that was told this can have closed since: what it had is
        // here now, and so is this.
        if !windows::has_keys(view) {
            windows::bring_forward(view, self.control);
        }
        self.asked_for(view);
        match computer.filter(|computer| *computer != self.connection.name()) {
            Some(computer) if !self.go_to(view, computer) => self.no_answer(view, computer),
            _ => press(self, view),
        }
        view.request_frame();
    }

    /// What was open to choose in has done its work.
    fn has_chosen(&mut self, view: View) {
        if self.finding.is_some() {
            self.put_search_away(view);
        }
        if self.bell_open() {
            self.close_bell(view);
        }
        if let Some(bar) = &mut self.bar {
            bar.peek(false);
        }
        self.pressed = None;
        view.request_frame();
    }

    /// A press in a list, done in the window it is for: one for this window
    /// comes back.
    pub(super) fn led_away(&mut self, view: View, action: Action) -> Option<Action> {
        self.see_windows(view);
        let Some(there) = self.window_for(&action) else { return Some(action) };
        let computer = self.computer_of(&action).to_owned();
        match action {
            // Which tab that shows, the list there says: each has had others
            // in front.
            Action::Open { computer: on, workspace, .. } => self.lead(view, there, &computer, move |there, view| {
                let terminal = there.bar.as_ref().and_then(|bar| bar.row_opens(&workspace));
                there.list_action(view, Action::Open { computer: on, workspace, terminal });
            }),
            // Its place among the others is this list's own.
            Action::Task(at) => {
                let task = self.bar.as_ref()?.tasks.get(at)?.clone();
                self.lead(view, there, &computer, move |there, view| there.open_run(view, task));
            }
            action => self.lead(view, there, &computer, move |there, view| there.list_action(view, action)),
        }
        None
    }

    /// A choice of a menu about a workspace or a tab that another window
    /// has, done there: one for this window comes back.
    pub(super) fn offer_led_away(&mut self, view: View, offer: Offer) -> Option<Offer> {
        let computer = self.connection.name().to_owned();
        let there = match &offer {
            Offer::Shell(workspace) | Offer::CloseRow(workspace) => self.window_of(&computer, workspace),
            Offer::Close(id) | Offer::Detach(id) | Offer::MoveTab(id, _) | Offer::Show(id, _) | Offer::TalkDo(id, _) | Offer::CarryAs(id, _) | Offer::GoOnWith(id, ..) | Offer::ChatTask(id, ..) | Offer::CarryTo(id, ..) | Offer::Bring(id, _) => self.window_with(&computer, *id),
            _ => None,
        };
        let Some(there) = there else { return Some(offer) };
        self.lead(view, there, &computer, move |there, view| there.take_offer(view, offer));
        None
    }

    /// A command that opens what the main window has, given in another one.
    /// Whether it was.
    pub(super) fn command_led_away(&mut self, view: View, number: isize) -> bool {
        let Some(command) = Command::numbered(number).filter(|_| !self.main()) else { return false };
        let Some(told) = of_moonship(command) else { return false };
        self.has_chosen(view);
        let computer = told.then(|| self.connection.name().to_owned());
        windows::tell_main(Word::Do(Box::new(move |main, view| {
            let there = computer.as_deref().is_none_or(|computer| computer == main.connection.name());
            // Asked for from here it opens, and never goes.
            if !there || !main.shows_already(command) {
                main.led(view, computer.as_deref(), |main, view| main.handle(view, Event::Command(number)));
            }
        })));
        self.show_main(view);
        true
    }

    fn shows_already(&self, command: Command) -> bool {
        match command {
            Command::Settings => self.screen.is_some(),
            Command::Shortcuts => self.settings_page().is_some_and(|(section, _)| section == crate::app::settings_screen::Section::Shortcuts),
            Command::Notifications => self.bell_open(),
            Command::PullRequests => self.pulls_page.is_some(),
            Command::ScheduledTasks => self.tasks_page.is_some(),
            Command::Welcome => self.welcome.is_some(),
            _ => false,
        }
    }

    /// Goes to the agent that waits first, of all there are: the main window
    /// knows those of every computer, whichever window asks.
    pub(super) fn show_waiting(&mut self, view: View) {
        if self.main() {
            return self.lead_to_waiting(view, view);
        }
        windows::tell_main(Word::Do(Box::new(move |main, here| main.lead_to_waiting(here, view))));
    }

    /// Leads the window that `asked` there, or says in it that none waits.
    fn lead_to_waiting(&mut self, view: View, asked: View) {
        let Some((route, id)) = self.waits_first() else {
            return match asked == view {
                true => self.does_not_fit(view, Command::ShowWaitingAgent),
                false => drop(windows::tell(asked, Word::Do(Box::new(|asked, view| asked.does_not_fit(view, Command::ShowWaitingAgent))))),
            };
        };
        self.lead_from(view, asked, route.name(), id);
    }

    /// Leads the window that `asked` to a Terminal of a computer, in
    /// whichever window it is.
    pub(super) fn lead_from(&mut self, view: View, asked: View, computer: &str, id: u32) {
        let show = move |there: &mut Viewer, view| {
            let route = there.connection.clone();
            there.visit_terminal(view, &route, id);
        };
        match self.window_with(computer, id) {
            Some(there) => self.pass(view, there, computer, show),
            None if asked != view => self.pass(view, view, computer, show),
            None => match self.route_of(computer) {
                Some(route) => self.visit_terminal(view, &route, id),
                None => self.no_answer(view, computer),
            },
        }
    }
}

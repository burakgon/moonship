//! The Scheduled Tasks page in the window: the computers it shows, and
//! where what is chosen on it goes.
use super::*;
use super::menu::{Menu, Offer};
use crate::app::page::Tone;
use crate::app::tasks_page::{Offered, Outcome, Repeat, S, Section, TasksPage};

impl Viewer {
    /// Opens the page, a section for each computer the window reaches: the
    /// one in front first. Asked again, it goes; `new` opens its form, with
    /// words a conversation gives where there are any.
    pub(super) fn open_tasks_page(&mut self, view: View, new: Option<Repeat>) {
        view.request_frame();
        if let Some(page) = &mut self.tasks_page {
            match new {
                Some(words) => page.new_task(&view.waker(), Some(words).filter(|from| !from.words.is_empty())),
                None => self.close_tasks_page(view),
            }
            return;
        }
        let mut sections = vec![section(&self.connection, self.bar.as_ref())];
        let routes = self.fleet.routes();
        let mut others: Vec<Section> = Vec::new();
        for (name, bar) in self.fleet.ready_bars() {
            if name == self.connection.name() {
                continue;
            }
            if let Some(route) = routes.iter().find(|route| route.name() == name) {
                others.push(section(route, Some(bar)));
            }
        }
        others.sort_by_key(|section| section.computer != "local");
        sections.extend(others);
        self.agent_picker = None;
        self.agents_card = None;
        self.pulls_page = None;
        self.finding = None;
        self.plugin_screen = super::plugin_screen::ScreenCard::default();
        self.screen = None;
        let mut page = TasksPage::new(sections);
        page.ask(&view.waker());
        if let Some(words) = new {
            page.new_task(&view.waker(), Some(words).filter(|from| !from.words.is_empty()));
        }
        self.tasks_page = Some(page);
        self.pressed = None;
        self.forget_pointer(view);
    }

    /// Opens the page on a task of the computer in front, as from its row
    /// in the Sidebar; `what` that row's menu chose for it is done there.
    pub(super) fn open_task(&mut self, view: View, id: String, what: Option<&'static str>) {
        if !self.main() {
            return self.have_main(view, true, move |main, view| main.open_task(view, id, what));
        }
        if self.tasks_page.is_none() {
            self.handle(view, Event::Command(Command::ScheduledTasks as isize));
        }
        if let Some(page) = &mut self.tasks_page {
            page.go_to(&view.waker(), self.connection.name(), id, what);
        }
        view.request_frame();
    }

    /// The menu of a task's row in the Sidebar: its last run where there is
    /// one to open, itself on its page, and what that page does with it.
    pub(super) fn task_row_menu(&self, index: usize) -> Menu {
        let mut menu = Menu::new();
        let Some(line) = self.bar.as_ref().and_then(|bar| bar.tasks.get(index)) else { return menu };
        let Some(row) = self.task_rows.rows().unwrap_or_default().iter().find(|row| row.id == line.id) else { return menu };
        menu.caption(&line.name);
        let offer = |what| Offer::Task(line.id.clone(), what);
        if line.opens() {
            menu.add("Open Last Run", offer("open"));
        }
        menu.add("Show in Scheduled Tasks", offer("show"));
        menu.rule();
        for (words, what) in crate::app::tasks_page::row_offers(row.on, row.running()) {
            if what == "delete" {
                menu.rule();
                menu.add(words, offer(what));
                menu.danger();
            } else {
                menu.add(words, offer(what));
            }
        }
        menu
    }

    /// What was chosen in it.
    pub(super) fn task_row_do(&mut self, view: View, id: String, what: &'static str) {
        if what != "open" {
            return self.open_task(view, id, Some(what).filter(|what| *what != "show"));
        }
        if let Some(at) = self.bar.as_ref().and_then(|bar| bar.tasks.iter().position(|task| task.id == id)) {
            self.list_action(view, crate::app::sidebar::Action::Task(at));
        }
    }

    /// "Repeat This…" of a message the person said in a chat: the form of
    /// a new task with its words and profile, going on in the conversation
    /// of the chat's Terminal (`window/of_message.rs`).
    pub(super) fn repeat_as_task(&mut self, view: View, from: Repeat) {
        if !self.main() {
            return self.have_main(view, true, move |main, view| main.repeat_as_task(view, from));
        }
        self.tasks_page = None;
        self.open_tasks_page(view, Some(from));
    }

    pub(super) fn close_tasks_page(&mut self, view: View) {
        self.tasks_page = None;
        native::set_pointer(Pointer::Arrow);
        view.tool_tip(None);
        view.request_frame();
    }

    pub(super) fn tasks_input(&mut self, view: View, event: &Event) -> bool {
        if matches!(event, Event::Wake) {
            crate::app::tasks_page::settle(&view.waker());
        }
        if self.tasks_page.is_none() {
            return false;
        }
        // A computer's profiles and projects told after the page opened
        // are offered by its form too.
        if matches!(event, Event::Frame | Event::Wake) {
            let local = self.bar.as_ref().and_then(chosen_from).map(|found| (self.connection.name().to_owned(), found));
            let others = self.fleet.ready_bars().filter(|(name, _)| *name != self.connection.name()).filter_map(|(name, bar)| chosen_from(bar).map(|found| (name.to_owned(), found)));
            let found: Vec<_> = local.into_iter().chain(others).collect();
            if let Some(page) = &mut self.tasks_page {
                for (computer, offered) in found {
                    page.found(&computer, offered);
                }
            }
        }
        // A press beside the page, on the sidebar or the bar, is theirs.
        let (mine, room) = (self.for_middle(event), self.middle_room());
        let Some(page) = &mut self.tasks_page else { return false };
        match event {
            Event::Frame => return false,
            Event::Files(paths) if page.asked_files => {
                page.asked_files = false;
                page.files_chosen(&view.waker(), paths.clone());
                view.request_frame();
                return true;
            }
            Event::Wake => {
                page.wake(view);
                if std::mem::take(&mut page.done) {
                    self.task_rows.ask_again();
                }
                return false;
            }
            Event::Command(number) => match Command::numbered(*number) {
                Some(Command::SelectAll) => {
                    page.select_all();
                    view.request_frame();
                    return true;
                }
                Some(Command::Find) => {
                    page.find(&view.waker(), room, self.glyphs.scale);
                    view.request_frame();
                    return true;
                }
                // The page is no place gone to: Back leads from it to where
                // the person was.
                Some(Command::CloseTerminal | Command::NavigateBack) => {
                    self.close_tasks_page(view);
                    return true;
                }
                Some(Command::NewScheduledTask) => {
                    page.new_task(&view.waker(), None);
                    view.request_frame();
                    return true;
                }
                Some(Command::ClearScrollback) => return true,
                Some(Command::Bigger | Command::Smaller | Command::ActualSize | Command::ScheduledTasks | Command::ToggleSidebar) | None => return false,
                Some(_) => {
                    self.close_tasks_page(view);
                    return false;
                }
            },
            Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Marked { .. } | Event::Scroll(_) | Event::Copy | Event::Left => {}
            Event::Drop { items, .. } => {
                let files: Vec<String> = items.iter().filter_map(|item| if let desktop::window::Dropped::File(path) = item { Some(path.clone()) } else { None }).collect();
                if page.form.is_some() && !files.is_empty() {
                    page.files_chosen(&view.waker(), files);
                    view.request_frame();
                }
                return true;
            }
            _ => return false,
        }
        // A tip of the page goes when the pointer leaves it.
        if page.tipped && (matches!(event, Event::Mouse(_)) && !mine || matches!(event, Event::Left)) {
            page.tipped = false;
            view.tool_tip(None);
        }
        if !mine {
            return false;
        }
        let outcome = page.input(view, event, room, self.glyphs.scale);
        // The tip of the icon under the pointer: "…", ×, and the keys of
        // what has them.
        if let Event::Mouse(mouse) = event
            && mouse.kind == MouseKind::Moved
        {
            let tip = page.tip(room, self.glyphs.scale, mouse.x, mouse.y);
            if tip.is_some() || page.tipped {
                view.tool_tip(tip.as_deref());
            }
            page.tipped = tip.is_some();
        }
        self.copy_told(view, event);
        let Some(page) = &mut self.tasks_page else { return true };
        match outcome {
            Outcome::Stay => {}
            Outcome::Close => self.close_tasks_page(view),
            Outcome::Menu(which, under) => {
                let mut menu = Menu::new();
                let choices = page.choices(which);
                if choices.is_empty() {
                    let words = match which {
                        S::Conversation => "No conversation there goes on as a chat",
                        S::Project => "Open a folder there first",
                        S::Model | S::Effort => "Its agent names none",
                        _ => "Nothing to choose",
                    };
                    menu.heading(words);
                }
                for (words, value, holds) in choices {
                    // What deletes the task comes last, in red.
                    let deletes = which == S::Actions && value == "delete";
                    if deletes {
                        menu.rule();
                    }
                    menu.choose(words, holds, Offer::TaskChoice(which, value));
                    if deletes {
                        menu.danger();
                    }
                }
                self.offer_at(view, menu, Some(under));
                if matches!(which, S::May | S::Overlap) {
                    self.menu_in_lines();
                }
            }
            Outcome::ChooseFiles => {
                page.asked_files = true;
                if !self.control
                    && let Err(reason) = view.choose_files("Choose files to go with the task's words", "Add")
                {
                    page.asked_files = false;
                    eprintln!("moonship: cannot ask for files: {reason}");
                }
            }
            Outcome::Open { section, terminal, chat, workspace, agent, session } => {
                let Some(route) = page.sections.get(section).map(|section| section.connection.clone()) else { return true };
                let open = if route.same(&self.connection) { self.bar.as_ref() } else { self.fleet.bar(&route) };
                let shown = open.is_some_and(|bar| bar.holds_run(terminal, &chat, &session, &workspace));
                if shown {
                    match self.window_with(route.name(), terminal) {
                        Some(there) => self.lead(view, there, route.name(), move |there, view| {
                            let route = there.connection.clone();
                            there.visit_terminal(view, &route, terminal);
                        }),
                        None => {
                            self.close_tasks_page(view);
                            self.visit_terminal(view, &route, terminal);
                        }
                    }
                } else if session.is_empty() {
                    page.say("Its Terminal is closed, and its agent kept no conversation to go on with.", Tone::Warn);
                } else if !route.same(&self.connection) {
                    page.say("Its Terminal is closed: bring that computer in front to go on with its conversation.", Tone::Warn);
                } else {
                    self.close_tasks_page(view);
                    let conversation = crate::app::conversations::Conversation {
                        agent,
                        id: session,
                        title: String::new(),
                        folder: String::new(),
                        used: 0,
                        chat: true,
                        running: false,
                        terminal: None,
                        profile: String::new(),
                        journal: false,
                    };
                    self.resume_conversation(view, route, conversation, Some(true));
                }
            }
        }
        true
    }

    /// A choice of a menu the page offered.
    pub(super) fn task_choice(&mut self, view: View, which: S, value: &str) {
        if let Some(page) = &mut self.tasks_page {
            page.pick(&view.waker(), which, value);
            view.request_frame();
        }
    }

    /// The next wake for a page whose signs turn, `every` so often: asked for
    /// once, however often something else has the window drawn until then.
    pub(super) fn wake_for_signs(&self, view: View, every: Duration) {
        let now = Instant::now();
        if self.sign_due.get().is_none_or(|due| due <= now) {
            self.sign_due.set(Some(now + every));
            view.waker().wake_after(every);
        }
    }

    pub(super) fn draw_tasks_page(&self, view: View, over: &mut Vec<Mark<'_>>) {
        if let Some(page) = &self.tasks_page {
            if let Some(at) = page.draw(self.middle_room(), self.glyphs.scale, &self.theme, over) {
                view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
            }
            if page.turns() {
                self.wake_for_signs(view, Duration::from_millis(500));
            }
        }
    }

    pub(super) fn describe_tasks_page(&self) -> String {
        self.tasks_page.as_ref().map(|page| page.describe(self.middle_room(), self.glyphs.scale)).unwrap_or_default()
    }
}

/// The page's section of the computer of `connection`, whose list is
/// `bar`: its profiles that start as a chat, and its projects.
fn section(connection: &Connection, bar: Option<&Bar>) -> Section {
    let here = if cfg!(target_os = "macos") { "This Mac" } else { "This computer" };
    let title = if connection.name() == "local" { here.to_owned() } else { connection.name().to_owned() };
    Section::new(connection.name().to_owned(), title, connection.clone(), bar.and_then(chosen_from).unwrap_or_default())
}

/// What a computer's bar offers a task, once it is in.
fn chosen_from(bar: &Bar) -> Option<Offered> {
    if !bar.projects.ready {
        return None;
    }
    let chats = &bar.projects.chat_agents;
    let profiles = bar.projects.profiles.clone().unwrap_or_default().into_iter().filter(|profile| chats.iter().any(|name| name == profile.agent.name())).collect();
    let mut projects: Vec<(String, String, bool)> = Vec::new();
    for ws in bar.projects.saved() {
        if !projects.iter().any(|(root, ..)| *root == ws.root) {
            projects.push((ws.root.clone(), ws.project.clone(), ws.has_git()));
        }
    }
    Some((profiles, projects, bar.projects.last_start.clone().unwrap_or_default()))
}

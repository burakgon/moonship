//! The page of a pull request in the window: the workspace it is of, who
//! its words go to, and what a press on it opens.
use super::handing::Words;
use super::menu::{Menu, Offer};
use super::*;
use crate::app::menus::Reach;
use crate::app::pull_page::{Beside, Outcome as Pulled, PullPage};

impl Viewer {
    /// Opens the page of pull request `number` of the workspace in front: of
    /// several repositories the one Changes has chosen. A computer of before
    /// 0.29 shows it on GitHub, as before.
    pub(super) fn open_pull_page(&mut self, view: View, number: u64, url: String) {
        let Some(ws) = self.bar.as_ref().and_then(|bar| bar.workspace_in_front()) else { return };
        let id = self.shipping.chosen().filter(|id| ws.holds(id)).unwrap_or(&ws.id).to_owned();
        self.open_pull_page_of(view, id, number, url);
    }

    /// The page of the pull request of the workspace in front, by what its
    /// computer saw last, else of its branch: View → Pull Request.
    pub(super) fn open_pull_page_in_front(&mut self, view: View) {
        let Some(bar) = &self.bar else { return };
        let Some(ws) = bar.workspace_in_front() else {
            return self.opening_failed(view, "Choose a workspace first: its branch's pull request shows.");
        };
        let (id, number, url) = bar.pull_to_show(ws, self.shipping.chosen());
        if !bar.projects.pulls && url.is_empty() {
            let why = bar.projects.no_pulls();
            return self.opening_failed(view, &why);
        }
        self.open_pull_page_of(view, id, number, url);
    }

    /// Opens the pull request at an address of GitHub in the tab of
    /// workspace `id`, where it is one of that workspace's repository, as
    /// far as it is known; whether it is. Another is a link as any other.
    pub(super) fn open_pull_at(&mut self, view: View, id: &str, url: &str) -> bool {
        let Some((repository, number)) = crate::app::pull_marks::at(url) else { return false };
        let Some(bar) = &self.bar else { return false };
        // Of a fork, the branch's own is in the repository it came from.
        let is = |id: &str| {
            let marked = bar.pulls.get(id).and_then(|mark| crate::app::pull_marks::at(&mark.url)).map(|(of, _)| of);
            [marked, self.shipping.repo_of(&self.connection, id)].into_iter().flatten().any(|of| of.eq_ignore_ascii_case(repository))
        };
        let of = match bar.projects.row_of(id) {
            Some(ws) => ws.each().map(|(id, _)| id).find(|id| is(id)),
            None => Some(id).filter(|id| is(id)),
        };
        let Some(of) = of.map(str::to_owned) else { return false };
        self.open_pull_page_of(view, of, number, url.to_owned());
        true
    }

    /// Opens the page of pull request `number` of workspace `id`, or of the
    /// repository `id` of one; 0 is the one of its branch.
    pub(super) fn open_pull_page_of(&mut self, view: View, id: String, number: u64, url: String) {
        let computer = self.connection.name().to_owned();
        if let Some(there) = self.window_of(&computer, &id) {
            return self.lead(view, there, &computer, move |there, view| there.open_pull_page_of(view, id, number, url));
        }
        let url_given = url.clone();
        let Some(bar) = &self.bar else { return };
        if !bar.projects.pulls {
            self.open_link(view, None, &url);
            return;
        }
        self.unveil();
        // A document in front waits in its own tab, one beside the Terminal
        // too: it would come back over the page.
        self.leave_document_in_its_tab();
        self.park_editor();
        self.agent_picker = None;
        self.finding = None;
        // The page kept of it, with what is written there: another pull
        // request in the same workspace has its own.
        let kept = |page: &PullPage| page.id == id && page.connection.same(&self.connection) && (page.number == number || page.number == 0);
        let page = match self.pull_pages.iter().position(kept) {
            Some(at) => {
                let mut page = self.pull_pages.remove(at);
                page.again(view, number);
                page
            }
            None => PullPage::open(view, self.connection.clone(), id, number, url),
        };
        // A tab of its workspace, which comes in front (0.31).
        let (page_id, number) = (page.id.clone(), page.number);
        self.pull_pages.insert(0, page);
        self.open_pull_tab(view, &page_id, number, &url_given);
        if let Some(key) = pull_tabs::tab_of(self.connection.name(), &page_id) {
            self.show_pull_tab(view, key);
        }
        self.tell_page_its_agent();
        self.pressed = None;
        self.forget_pointer(view);
        view.request_frame();
    }

    /// Puts the page in front behind its tab: the chat of its workspace
    /// shows again, and the tab stays in the strip.
    pub(super) fn close_pull_page(&mut self, view: View) {
        self.park_pull();
        self.button_went();
        self.pull_focus = false;
        native::set_pointer(Pointer::Arrow);
        view.tool_tip(None);
        view.request_frame();
    }

    /// The first Terminal of the page's workspace.
    fn page_terminal(&self) -> Option<u32> {
        let page = self.pull_page.as_ref().filter(|page| page.connection.same(&self.connection))?;
        self.first_terminal(&page.id)
    }

    pub(super) fn first_terminal(&self, workspace: &str) -> Option<u32> {
        let bar = self.bar.as_ref()?;
        bar.open_in(bar.projects.row_of(workspace)?).next()
    }

    /// The repository of the page in front, where its workspace has several,
    /// and the open pull requests that go with it: those of the others, from
    /// a branch of the same name.
    fn tell_page_what_goes_with_it(&mut self) {
        let Some(page) = &mut self.pull_page else { return };
        let bar = self.bar.as_ref().filter(|_| page.connection.same(&self.connection));
        let Some((bar, ws)) = bar.and_then(|bar| Some((bar, bar.projects.row_of(&page.id).filter(|ws| ws.several())?))) else {
            (page.repository, page.beside) = (None, Vec::new());
            return;
        };
        page.repository = ws.repository(&page.id).cloned();
        let branch = page.repository.as_ref().map(|of| of.branch.as_str()).unwrap_or_default();
        let others = bar.pulls_of(ws).filter(|(id, _, mark)| *id != page.id && matches!(mark.state.as_str(), "open" | "draft"));
        let others = others.filter_map(|(id, _, mark)| Some((ws.repository(id).filter(|of| of.branch == branch)?, mark)));
        page.beside = others.map(|(of, mark)| Beside { id: of.id.clone(), name: of.name.clone(), short: of.short.clone(), number: mark.number, url: mark.url.clone() }).collect();
    }

    pub(super) fn tell_page_its_agent(&mut self) {
        self.tell_page_what_goes_with_it();
        let agent = self.page_terminal().and_then(|first| {
            let agents = self.agents_beside(first);
            let bar = self.bar.as_ref()?;
            match agents.as_slice() {
                [] => None,
                &[(id, _)] => Some(bar.terminal_facts(id).and_then(|facts| crate::agents::Agent::named(facts.app())).map_or_else(|| bar.name(id).into_owned(), |agent| agent.title().to_owned())),
                _ => Some("the agent you choose".to_owned()),
            }
        });
        if let Some(page) = &mut self.pull_page {
            page.agent = agent;
        }
    }

    /// Takes what the computers said for the page.
    pub(super) fn tend_pull_page(&mut self, view: View) {
        // Those of the computer in front wait for the next way to it, and of
        // any those with words that are not sent.
        self.pull_pages.retain(|page| !page.connection.retired() || page.unsent() || page.connection.same(&self.connection));
        for page in &mut self.pull_pages {
            page.hear(view);
        }
        self.tend_page_in_front(view);
        self.tell_what_pages_read();
    }

    fn tend_page_in_front(&mut self, view: View) {
        let Some(page) = &mut self.pull_page else { return };
        if page.connection.retired() && !page.connection.same(&self.connection) {
            self.close_pull_page(view);
            return;
        }
        let unknown = page.number == 0;
        if let Some(Pulled::Tell(text)) = page.wake(view) {
            let id = page.id.clone();
            self.close_pull_page(view);
            self.tell_workspace_agent(view, &id, text);
        } else if unknown && page.number != 0 {
            // The one of its branch is known now: its page is the one kept.
            let kept = |kept: &PullPage| kept.id == page.id && kept.number == page.number && kept.connection.same(&page.connection);
            if let Some(at) = self.pull_pages.iter().position(kept) {
                let mut kept = self.pull_pages.remove(at);
                kept.again(view, kept.number);
                self.pull_page = Some(kept);
            }
        }
        self.tell_page_its_agent();
    }

    /// What the pages read of their pull requests is said in Changes and in
    /// the list as well, as that one is merged now.
    fn tell_what_pages_read(&mut self) {
        for page in self.pull_page.iter_mut().chain(&mut self.pull_pages) {
            let Some(mark) = page.news() else { continue };
            self.shipping.saw_pull(&page.connection, &page.id, &mark);
            let listed = self.bar.as_ref().filter(|_| page.connection.same(&self.connection)).and_then(|bar| bar.pulls.get(&page.id));
            if listed.is_some_and(|listed| listed.number == mark.number && (&listed.state, &listed.checks) != (&mark.state, &mark.checks)) {
                self.pull_marks.again();
            }
        }
    }

    /// Gives the words to the workspace's agent for the person to read and
    /// send: a chat in its message field, a Terminal in its prompt.
    fn tell_workspace_agent(&mut self, view: View, workspace: &str, text: String) {
        let Some(first) = self.first_terminal(workspace) else {
            return self.opening_failed(view, "Start an agent in this workspace first.");
        };
        self.ask_agent(view, first, Words { text, notes: None, files: Vec::new() });
    }

    /// The tab in front, its key.
    pub(super) fn pull_in_front(&self) -> Option<u64> {
        let page = self.pull_page.as_ref().filter(|page| page.connection.same(&self.connection))?;
        pull_tabs::tab_of(self.connection.name(), &page.id)
    }

    /// Whether what is typed goes to the page: not to what is over it, to the
    /// list, to a field of the right panel, or to the chat beside it.
    pub(super) fn pull_has_keys(&self) -> bool {
        self.pull_page.is_some() && self.pull_focus && !self.tool_in_front() && !self.keys_beside()
    }

    /// Whether a press is on a Terminal's tab of the strip, or on a page's.
    fn on_a_tab(&self, x: f64, y: f64) -> bool {
        self.bar.as_ref().is_some_and(|bar| !bar.owns(x) && !bar.panel_covers(x) && bar.tab_at(x, y).is_some())
    }

    /// The next tab and the one before go from this one: it stays in its
    /// place in the strip (0.31).
    pub(super) fn step_from_pull(&mut self, event: &Event) {
        if self.pull_page.is_some()
            && matches!(event, Event::Command(number) if matches!(Command::numbered(*number), Some(Command::NextTerminal | Command::PreviousTerminal)))
        {
            self.pull_focus = true;
        }
    }

    /// The page in its tab gets the presses in its room, and the keys while
    /// it has them: beside the chat, a press on the chat gives the keys to
    /// the chat. What lies over the page and the right panel's fields have
    /// had the event before it.
    pub(super) fn pull_page_input(&mut self, view: View, event: &Event) -> bool {
        if self.pull_page.is_none() {
            return false;
        }
        let typed = matches!(event, Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Marked { .. } | Event::Copy);
        // A name being written has the keys, and a press beside it keeps it.
        let all = matches!(event, Event::Command(number) if Command::numbered(*number) == Some(Command::SelectAll));
        if self.tool_in_front() && (typed || all || matches!(event, Event::Mouse(_))) {
            return false;
        }
        let room = self.pull_room();
        // In a narrow window the Sidebar and the panel lie over it.
        let clear = |x: f64, y: f64| self.bar.as_ref().is_none_or(|bar| bar.main_area().contains(x, y) && !bar.owns(x) && !bar.panel_covers(x));
        match event {
            // A drag that began elsewhere, as at the panel's edge, goes on
            // over it.
            Event::Mouse(mouse) if matches!(mouse.kind, MouseKind::Dragged | MouseKind::Up) && (self.pressed.is_some() || self.held.is_some()) => return false,
            // One that began in it goes on beside it too.
            Event::Mouse(mouse) if self.pull_held && matches!(mouse.kind, MouseKind::Dragged | MouseKind::Up) => self.pull_held = mouse.kind == MouseKind::Dragged,
            Event::Mouse(mouse) if !room.contains(mouse.x, mouse.y) || !clear(mouse.x, mouse.y) => {
                if mouse.kind == MouseKind::Down {
                    if clear(mouse.x, mouse.y) {
                        self.pull_focus = false;
                    } else if mouse.button == 0 && self.on_a_tab(mouse.x, mouse.y) {
                        // As a file does: a tab pressed can be dragged into
                        // the split the page covers.
                        self.close_pull_page(view);
                    }
                }
                return false;
            }
            Event::Mouse(mouse) if mouse.kind == MouseKind::Down => (self.pull_focus, self.pressed, self.pull_held) = (true, None, true),
            Event::Scroll(scroll) if !room.contains(scroll.x, scroll.y) || !clear(scroll.x, scroll.y) => return false,
            Event::Drop { x, y, .. } if clear(*x, *y) && !room.contains(*x, *y) => return false,
            _ if typed && !self.pull_focus => return false,
            // What a field of the panel leaves of the keys is not the page's.
            _ if typed && self.panel_has_keys() => return true,
            _ => {}
        }
        let Some(page) = &mut self.pull_page else { return false };
        match event {
            Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Marked { .. } | Event::Scroll(_) | Event::Copy | Event::Left => {}
            Event::Drop { .. } => return true,
            Event::Command(number) => {
                match Command::numbered(*number) {
                    Some(Command::SelectAll) if page.select_all() => {}
                    // As a file's tab closes; what was written on the page
                    // is kept, and there again when it opens.
                    Some(Command::CloseTerminal) => match self.pull_in_front() {
                        Some(key) => self.close_pull_tab(view, key),
                        None => self.close_pull_page(view),
                    },
                    Some(Command::ClearScrollback) => {}
                    Some(Command::Bigger | Command::Smaller | Command::ActualSize) | None => return false,
                    // ⌘D and ⇧⌘D are the tab's moves, and the next tab and the
                    // one before go from this one: the page stays (0.31).
                    Some(Command::NewPaneRight | Command::NewPaneBelow | Command::NextTerminal | Command::PreviousTerminal) => return false,
                    Some(Command::Quit) => return false,
                    // What is for the document in front (Find, scrolling)
                    // goes to the Files tab's diff where it shows; else the
                    // page stays, with what is written in it, and nothing
                    // goes to the Terminal behind it.
                    Some(command) if command.reach() == Reach::Document => {
                        let took = page.files_command(view, event, room, self.glyphs.scale, &self.theme);
                        if !took || Self::only_of_a_file(command) {
                            self.does_not_fit(view, command);
                        }
                    }
                    // What changes the window (the sidebar, a split's size)
                    // leaves the page where it is.
                    Some(command) if matches!(command.reach(), Reach::Window | Reach::Behind) => return false,
                    // What goes to a Terminal or opens in front puts the page
                    // behind its tab, with what is written in it.
                    Some(_) => {
                        self.close_pull_page(view);
                        return false;
                    }
                }
                view.request_frame();
                return true;
            }
            _ => return false,
        }
        let outcome = page.input(view, event, room, self.glyphs.scale, &self.theme);
        // Esc closes nothing of a tab (0.31); the page's own close button
        // closes the tab, as its × does.
        let esc = matches!(event, Event::Key(key) if key.code == 0x35);
        let outcome = match outcome {
            Pulled::Close if esc => Pulled::Stay,
            Pulled::Close => {
                if let Some(key) = self.pull_in_front() {
                    self.close_pull_tab(view, key);
                }
                return true;
            }
            other => other,
        };
        self.copy_told(view, event);
        self.pulled(view, outcome);
        true
    }

    /// Does what the page asked of the window.
    fn pulled(&mut self, view: View, outcome: Pulled) {
        let Some(page) = &self.pull_page else { return };
        let (id, methods, more, people, anyway, answer) = (page.id.clone(), page.methods(), page.more(), page.people(), page.anyway(), page.answer_item());
        match outcome {
            Pulled::Stay => {}
            Pulled::Close => {}
            Pulled::Url(url) => self.open_link(view, None, &url),
            Pulled::Methods(under) => {
                let mut menu = Menu::new();
                if let Some(title) = answer {
                    menu.add(title, Offer::Pull("answer".to_owned()));
                    menu.rule();
                }
                // Where something holds the merge back, the methods are how
                // a merge past it goes, which the last item asks for.
                if anyway.is_some() && methods.len() > 1 {
                    menu.heading("Merge Method");
                }
                if anyway.is_none() || methods.len() > 1 {
                    for (title, holds, word) in methods {
                        menu.choose(title.to_owned(), holds, Offer::Pull(format!("method:{word}")));
                    }
                }
                if let Some(title) = anyway {
                    if !menu.is_empty() {
                        menu.rule();
                    }
                    menu.add(title, Offer::Pull("merge-anyway".to_owned()));
                }
                menu.end();
                self.offer_at(view, menu, Some(under));
            }
            Pulled::More(under) => {
                let mut menu = self.pull_more_menu(more);
                menu.end();
                self.offer_at(view, menu, Some(under));
            }
            Pulled::People(under) => {
                let mut menu = Menu::new();
                for (name, asked) in people {
                    let word = if asked { format!("unrequest:{name}") } else { format!("request:{name}") };
                    menu.choose(name, asked, Offer::Pull(word));
                }
                self.offer_at(view, menu, Some(under));
            }
            Pulled::Tell(text) => {
                self.close_pull_page(view);
                self.tell_workspace_agent(view, &id, text);
            }
            Pulled::Ask(text) => {
                let text = self.about(&id, text);
                self.close_pull_page(view);
                self.tell_workspace_agent(view, &id, text);
            }
            Pulled::Menu(under, items) => {
                let mut menu = Menu::new();
                for item in items {
                    match item {
                        Some((title, _, word)) if word == "none" => menu.heading(title),
                        Some((title, ticked, word)) => {
                            let deletes = word.starts_with("comment-delete:");
                            menu.choose(title, ticked, Offer::Pull(word));
                            if deletes {
                                menu.danger();
                            }
                        }
                        None => menu.rule(),
                    }
                }
                self.offer_at(view, menu, Some(under));
            }
            Pulled::Notes(press) => self.pull_notes_press(view, &id, press),
            Pulled::Beside(one) => self.open_pull_page_of(view, one.id, one.number, one.url),
            Pulled::Offers(name, offers) => self.pressed_menu(view, &name, offers, |offer| match offer {
                crate::app::changes::Offer::Pressed(at) => Offer::Pull(format!("pressed:{at}")),
                offer => Offer::Review(offer),
            }),
        }
    }

    /// The page's "…": its links and Refresh, the Files tab's View and what
    /// the agent is told in menus beside it, and Close Pull Request… in red
    /// at its foot.
    fn pull_more_menu(&self, more: Vec<Option<(String, &'static str)>>) -> Menu {
        let mut menu = Menu::new();
        let Some(page) = &self.pull_page else { return menu };
        for item in more {
            match item {
                None => menu.rule(),
                Some((title, "view")) => {
                    let mut sub = Menu::new();
                    for item in page.view_items() {
                        let Some(item) = item else {
                            sub.rule();
                            continue;
                        };
                        let finds = item.word == "view:find";
                        match item.ticked {
                            Some(on) => sub.choose(item.title, on, Offer::Pull(item.word)),
                            None => sub.add(item.title, Offer::Pull(item.word)),
                        }
                        match item.key {
                            _ if finds => sub.keys_of(Command::Find),
                            Some((key, held)) => sub.key(&crate::app::popup::key_text(key, held)),
                            None => {}
                        }
                    }
                    menu.sub(title, sub);
                }
                Some((title, "tell")) => {
                    let mut sub = Menu::new();
                    for item in page.tell_menu() {
                        match item {
                            Some((title, ticked, word)) => sub.choose(title, ticked, Offer::Pull(word)),
                            None => sub.rule(),
                        }
                    }
                    menu.sub(title, sub);
                }
                Some((title, word)) => {
                    menu.add(title, Offer::Pull(word.to_owned()));
                    match word {
                        "refresh" => menu.key("R"),
                        "close" => menu.danger(),
                        _ => {}
                    }
                }
            }
        }
        menu
    }

    /// A press of the Files tab's notes: they go to the agent of the page's
    /// workspace, as a diff's go to its Terminal's.
    fn pull_notes_press(&mut self, view: View, workspace: &str, press: crate::app::line_notes::head::Press) {
        let Some(first) = self.first_terminal(workspace) else {
            return self.opening_failed(view, "Start an agent in this workspace first.");
        };
        let place = self.pull_page.as_ref().and_then(PullPage::files_notes_store);
        self.notes_press(view, first, place, press);
    }

    /// What the head of the Files tab's diff says of its notes: read again
    /// with every frame, as the diff in front is told.
    fn tell_pull_notes(&mut self) {
        let Some(place) = self.pull_page.as_ref().and_then(PullPage::files_notes_store) else { return };
        let shown = self.notes_shown(self.page_terminal().unwrap_or(0), Some(place));
        if let Some(page) = &mut self.pull_page {
            page.tell_files_notes(shown);
        }
    }

    /// What was chosen in a menu of the page.
    pub(super) fn pull_pick(&mut self, view: View, word: &str) {
        if let Some(word) = word.strip_prefix("list:") {
            return self.pulls_pick(view, word);
        }
        if let Some(word) = word.strip_prefix("form:") {
            return self.request_pick(view, word);
        }
        if let Some(page) = &mut self.pull_page {
            let outcome = page.pick(view, word);
            self.pulled(view, outcome);
        }
    }

    pub(super) fn pull_page_turns(&self) -> bool {
        self.pull_page.as_ref().is_some_and(PullPage::turns)
    }

    /// The Files tab's diff, drawn before the page's head and cards, and
    /// where a comment on a line of it is written.
    pub(super) fn draw_pull_files(&mut self, view: View) -> (Vec<Mark<'static>>, Option<Rect>) {
        let room = self.pull_room();
        let mut marks = Vec::new();
        self.tell_pull_notes();
        let keys = self.pull_has_keys();
        let mut caret = None;
        if let Some(page) = &mut self.pull_page {
            page.has_keys(keys);
            caret = page.draw_files(view, room, self.glyphs.scale, &self.theme, &mut marks);
        }
        (marks, caret)
    }

    pub(super) fn draw_pull_page(&self, view: View, marks: &mut Vec<Mark<'_>>, (files, comment): (Vec<Mark<'static>>, Option<Rect>)) {
        let (Some(page), Some(bar)) = (&self.pull_page, &self.bar) else { return };
        marks.extend(files);
        let keys = self.pull_has_keys();
        page.has_keys(keys);
        // The Terminals behind it told where they are written in since the
        // diff was drawn.
        if let Some(at) = page.draw(bar.step(), self.pull_room(), self.glyphs.scale, &self.theme, marks).or(comment).filter(|_| keys) {
            view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
        }
        self.round_off(self.pull_room(), marks);
    }

    pub(super) fn describe_pull_page(&self) -> String {
        let Some(page) = &self.pull_page else { return String::new() };
        page.has_keys(self.pull_has_keys());
        page.describe(self.pull_room(), self.glyphs.scale, &self.theme)
    }
}

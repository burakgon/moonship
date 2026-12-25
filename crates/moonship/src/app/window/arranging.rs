//! The order of the list and its groups, changed by the person: from the
//! menus of its headings and rows, by the keys, and a group's name written
//! where it stands. What is changed shows at once; the computer that has
//! the projects keeps it, and tells every window and phone.
use super::menu::{Menu, Offer};
use super::*;
use super::tidying::Back;
use crate::app::projects::{NAMING, ProjectGroup, Projects, not_there, older_there};
use crate::app::sidebar::{Action, Banded, Landing, Thing};
use crate::app::tidy;
use crate::projects::settings::COLORS;

/// What a menu changes in the list of a computer.
#[derive(Clone)]
pub(super) enum Arrange {
    /// In the words of the computer's own command.
    Do(Vec<String>),
    /// A new group of the project with this folder: its name is asked for.
    Group(String),
    /// Another name for the group with this id.
    Name(String),
    /// The group with this id is none any more.
    Apart(String),
}

impl Arrange {
    fn words<const N: usize>(words: [&str; N]) -> Arrange {
        Arrange::Do(words.map(str::to_owned).to_vec())
    }
}

impl Viewer {
    /// The projects of a computer whose list is here.
    pub(super) fn projects_of(&self, computer: &str) -> Option<&Projects> {
        if computer == self.connection.name() {
            return self.bar.as_ref().map(|bar| &bar.projects);
        }
        self.fleet.ready_bars().find(|(name, _)| *name == computer).map(|(_, bar)| &bar.projects)
    }

    /// The same, to change them: or what is said where that computer is not
    /// there or does not know how.
    fn projects_to_arrange(&mut self, computer: &str) -> Result<&mut Projects, String> {
        let route = if computer == self.connection.name() { Some(self.connection.clone()) } else { self.fleet.routes().into_iter().find(|route| route.name() == computer) };
        let route = route.filter(|route| !route.stale()).ok_or_else(|| not_there(computer))?;
        let bar = if route.same(&self.connection) { self.bar.as_mut() } else { self.fleet.bar_mut(&route) };
        match bar.map(|bar| &mut bar.projects).filter(|projects| projects.ready) {
            Some(projects) if projects.arranges => Ok(projects),
            Some(_) => Err(older_there(computer)),
            None => Err(not_there(computer)),
        }
    }

    pub(super) fn take_arrange(&mut self, view: View, computer: &str, what: Arrange) {
        match what {
            Arrange::Do(words) => {
                let _ = self.arrange(view, computer, &words.iter().map(String::as_str).collect::<Vec<_>>());
            }
            Arrange::Apart(id) => {
                let Some(group) = self.projects_of(computer).and_then(|projects| projects.group(&id)).cloned() else { return };
                if self.arrange(view, computer, &["groups", "apart", &id]).is_ok() {
                    self.tell_done(view, format!("Took {} apart. Its projects stay where they are.", group.name), Back::Group(computer.to_owned(), group));
                }
            }
            Arrange::Group(root) => {
                if let Err(why) = self.projects_to_arrange(computer).and_then(|projects| projects.begin_group(&root)) {
                    return self.tell_failure(view, &why);
                }
                self.arranged(view);
                self.write_group_name(view, computer, NAMING);
            }
            Arrange::Name(id) => {
                if let Err(why) = self.projects_to_arrange(computer).map(drop) {
                    return self.tell_failure(view, &why);
                }
                self.write_group_name(view, computer, &id);
            }
        }
    }

    /// Makes a group again that was taken apart, with its name and its
    /// colour, of those of its projects that went into no other since.
    pub(super) fn group_again(&mut self, view: View, computer: &str, group: &ProjectGroup) {
        let free = |projects: &Projects, root: &str| projects.group_of(root).is_none() && projects.saved().any(|ws| ws.root == root);
        let left: Vec<&str> = match self.projects_of(computer) {
            Some(projects) => group.projects.iter().map(String::as_str).filter(|root| free(projects, root)).collect(),
            None => return self.tell_failure(view, &not_there(computer)),
        };
        if left.is_empty() {
            return;
        }
        if let Ok(Some(id)) = self.arrange(view, computer, &[&["groups", "new", &group.name], &left[..]].concat()) {
            let colour = group.hue.and_then(|hue| COLORS.get(hue)).copied().unwrap_or("none");
            let _ = self.arrange(view, computer, &["groups", "color", &id, colour]);
        }
    }

    /// Changes a computer's list in the words of its command, or says why
    /// it does not. Of a new group, the id it goes by.
    fn arrange(&mut self, view: View, computer: &str, words: &[&str]) -> Result<Option<String>, ()> {
        match self.projects_to_arrange(computer).and_then(|projects| projects.arrange(words)) {
            Ok(made) => {
                self.arranged(view);
                Ok(made)
            }
            Err(why) => {
                self.tell_failure(view, &why);
                Err(())
            }
        }
    }

    /// The list stands as it was changed, and its computer is told of it.
    fn arranged(&mut self, view: View) {
        self.update_groups(view);
        view.request_frame();
        view.waker().wake();
    }

    /// Nothing of the list or the strip is held any more: what was dragged
    /// in the list is where it was.
    pub(super) fn hold_nothing(&mut self, view: View) {
        self.held = None;
        if self.bar.as_mut().is_some_and(Bar::put_back) {
            view.request_frame();
        }
    }

    /// The pointer went on with the button held on something of the list:
    /// whether that is dragged by now.
    pub(super) fn drags_on(&mut self, view: View, x: f64, y: f64) -> bool {
        let far = DRAG * self.glyphs.scale;
        if !self.bar.as_mut().is_some_and(|bar| bar.drag_on(x, y, far)) {
            return false;
        }
        // Nothing it passes over is lit.
        self.forget_pointer(view);
        native::set_pointer(Pointer::Arrow);
        view.request_frame();
        true
    }

    /// What is dragged is let go of: it goes where the line or the ring is,
    /// and stays where it was if there is none.
    pub(super) fn drop_dragged(&mut self, view: View) {
        view.request_frame();
        let Some((computer, thing, landing)) = self.bar.as_mut().and_then(Bar::let_fall) else { return };
        match landing {
            Landing::Moved(words) => {
                let _ = self.arrange(view, &computer, &words.iter().map(String::as_str).collect::<Vec<_>>());
            }
            // Two projects put together are a group from now on; what it is
            // called is written next, and Esc leaves it with this name.
            Landing::With(project) => {
                let name = self.projects_of(&computer).map(Projects::free_name).unwrap_or_default();
                if let Ok(Some(id)) = self.arrange(view, &computer, &["groups", "new", &name, &project, &thing.word()]) {
                    self.write_group_name(view, &computer, &id);
                }
            }
            Landing::Beside { terminal, after } => {
                let Thing::Agent(id) = thing else { return };
                self.move_agent(view, &computer, id, terminal, after);
            }
        }
    }

    /// Moves the tab of an agent right after that of another one, or right
    /// before it, on whichever computer the two are. The list shows it there
    /// at once.
    fn move_agent(&mut self, view: View, computer: &str, id: u32, beside: u32, after: bool) {
        if computer == self.connection.name() {
            if let Some(at) = self.bar.as_mut().and_then(|bar| bar.stand_beside(id, beside, after)) {
                let _ = self.requests.send((Request::Move { id, at }, None));
            }
        } else if let Some(route) = self.fleet.routes().into_iter().find(|route| route.name() == computer)
            && let Some(at) = self.fleet.bar_mut(&route).and_then(|bar| bar.stand_beside(id, beside, after))
        {
            self.sends(tidy::tell(route, Request::Move { id, at }, view.waker()));
        }
        self.arranged(view);
    }

    /// Esc puts back what is dragged in the list, whatever is in front.
    pub(super) fn puts_back(&mut self, view: View, event: &Event) -> bool {
        matches!(event, Event::Key(key) if key.kind == Some(KeyKind::Down) && key.code == ESCAPE && !key.composing)
            && self.bar.as_ref().is_some_and(|bar| bar.drags_in().is_some())
            && self.let_go(view)
    }

    /// A frame of what is dragged: the list goes on under it at its ends,
    /// and it is put back once nothing holds it.
    pub(super) fn tend_dragged(&mut self, view: View) {
        let held = self.held.is_some();
        let Some(bar) = &mut self.bar else { return };
        if !held {
            bar.put_back();
        } else if bar.scroll_under(Instant::now()) {
            view.request_frame();
        }
    }

    /// Says why a computer did not change its list: it stands there again as
    /// that computer has it. And why what is dragged there goes nowhere,
    /// once that computer is gone; what is gone from its list is let go of.
    pub(super) fn tend_arranging(&mut self, view: View) {
        if let Some(computer) = self.bar.as_ref().and_then(Bar::drags_in).map(str::to_owned)
            && let Err(why) = self.projects_to_arrange(&computer).map(drop)
        {
            self.let_go(view);
            self.tell_failure(view, &why);
        }
        if self.bar.as_ref().is_some_and(Bar::drags_gone) {
            self.hold_nothing(view);
        }
        let mut why = self.bar.as_mut().and_then(|bar| bar.projects.refusal());
        for route in self.fleet.routes() {
            why = why.or_else(|| self.fleet.bar_mut(&route)?.projects.refusal());
        }
        if let Some(why) = why {
            self.update_groups(view);
            self.tell_failure(view, &why);
        }
    }

    /// Opens the name of a group for writing, in its heading.
    fn write_group_name(&mut self, view: View, computer: &str, id: &str) {
        let Some(name) = self.projects_of(computer).and_then(|projects| projects.group(id)).map(|group| group.name.clone()) else { return };
        self.leave_pages(view);
        if let Some(bar) = &mut self.bar {
            bar.show_thing(computer, &Thing::Group(id.to_owned()));
        }
        self.renaming = Some(Prompt::new(Named::Group { computer: computer.to_owned(), id: id.to_owned() }, name));
        view.request_frame();
    }

    /// The second click on a group's name writes it anew: its fold, which
    /// the first one changed, is as it was.
    pub(super) fn click_group_name(&mut self, view: View, band: &Banded) {
        if let Some(bar) = &mut self.bar
            && bar.fold_back(&band.computer, &band.id)
        {
            bar.keep_folded();
        }
        self.take_arrange(view, &band.computer, Arrange::Name(band.id.clone()));
    }

    /// The name of a group is what is written by now. One that cannot be
    /// leaves the field open with the reason under it, where the person is
    /// still at it: `stays`; else the group is called as it was, and a new
    /// one goes.
    pub(super) fn keep_group_name(&mut self, view: View, mut renaming: Prompt, stays: bool) {
        let Named::Group { computer, id } = renaming.what.clone() else { return };
        let name = renaming.name.value.clone();
        let projects = match self.projects_to_arrange(&computer) {
            Ok(projects) => projects,
            Err(why) => {
                self.renaming = Some(renaming);
                self.give_up_name(view);
                return self.tell_failure(view, &why);
            }
        };
        let kept = match () {
            _ if id == NAMING => projects.end_group(Some(&name)),
            _ if renaming.given().is_none() => Ok(()),
            _ => projects.arrange(&["groups", "rename", &id, &name]).map(drop),
        };
        if let Err(why) = kept {
            let there = projects.group(&id).is_some();
            renaming.wrong = Some(why.clone());
            self.renaming = Some(renaming);
            if there && stays {
                return view.request_frame();
            }
            self.give_up_name(view);
            if !there {
                self.tell_failure(view, &why);
            }
        }
        self.arranged(view);
    }

    /// Leaves the name that is being written as it was; a new group that
    /// has none yet goes.
    pub(super) fn give_up_name(&mut self, view: View) {
        if let Some(Prompt { what: Named::Group { computer, id }, .. }) = self.renaming.take()
            && id == NAMING
        {
            let bars = self.fleet.routes().into_iter().find(|route| route.name() == computer);
            let bar = match bars {
                Some(route) => self.fleet.bar_mut(&route),
                None => self.bar.as_mut(),
            };
            let _ = bar.map(|bar| bar.projects.end_group(None));
            self.arranged(view);
        }
        view.request_frame();
    }

    /// Return keeps the name written, and so does a press beside its field.
    /// A group's that cannot be is told of once: a second press beside it
    /// lets go of it.
    pub(super) fn settle_name(&mut self, view: View, pressed: bool) {
        match self.renaming.take() {
            Some(renaming) if matches!(renaming.what, Named::Group { .. }) => {
                let stays = !pressed || renaming.wrong.is_none();
                self.keep_group_name(view, renaming, stays);
            }
            renaming => {
                self.renaming = renaming;
                self.keep_name(view);
            }
        }
    }

    /// The menu of a group's heading: what it does, where it stands, what
    /// it is called, and Take Group Apart last.
    pub(super) fn group_menu(&self, band: &Banded) -> Menu {
        let mut menu = Menu::new();
        let (Some(bar), Some(group)) = (&self.bar, self.projects_of(&band.computer).and_then(|projects| projects.group(&band.id))) else { return menu };
        let offer = |what| Offer::Arrange(band.computer.clone(), what);
        menu.caption(&group.name);
        let folded = bar.band_folded(&band.computer, &group.id);
        menu.add(if folded { "Show Group" } else { "Fold Group" }, Offer::List(Action::Fold { computer: band.computer.clone(), project: group.id.clone() }));
        self.step_items(&mut menu, &band.computer, &Thing::Group(group.id.clone()));
        menu.rule();
        menu.add("Rename Group…", offer(Arrange::Name(group.id.clone())));
        let mut colours = Menu::new();
        for (hue, word) in COLORS.into_iter().enumerate() {
            let title: String = word.char_indices().map(|(at, c)| if at == 0 { c.to_ascii_uppercase() } else { c }).collect();
            colours.choose(title, group.hue == Some(hue), offer(Arrange::words(["groups", "color", &group.id, word])));
            colours.dot(Some(hue));
        }
        colours.rule();
        colours.choose("None", group.hue.is_none(), offer(Arrange::words(["groups", "color", &group.id, "none"])));
        colours.dot(None);
        menu.sub("Colour", colours);
        menu.rule();
        menu.add("Take Group Apart", offer(Arrange::Apart(group.id.clone())));
        menu
    }

    /// Where a project stands: the groups of its computer, the one it is in
    /// ticked; and a step up or down the list.
    pub(super) fn group_items(&self, menu: &mut Menu, computer: &str, root: &str) {
        let (Some(bar), Some(projects)) = (&self.bar, self.projects_of(computer).filter(|projects| projects.ready)) else { return };
        let offer = |what| Offer::Arrange(computer.to_owned(), what);
        let within = projects.group_of(root).map(|group| &group.id);
        let mut groups = Menu::new();
        for group in &projects.groups {
            groups.choose(&group.name, within == Some(&group.id), offer(Arrange::words(["groups", "put", root, &group.id])));
            groups.dot(group.hue);
        }
        if !projects.groups.is_empty() {
            groups.rule();
            groups.choose("No Group", within.is_none(), offer(Arrange::words(["groups", "put", root, "none"])));
            groups.rule();
        }
        // It would be named in its heading, and has none while all that is
        // in it stands on top of the list.
        if bar.on_top(computer, root) {
            groups.add("New Group…", Offer::Off);
            groups.off();
            groups.line("What is pinned stands above every group: unpin it first");
        } else {
            groups.add("New Group…", offer(Arrange::Group(root.to_owned())));
        }
        menu.rule();
        menu.sub("Move to Group", groups);
        self.step_items(menu, computer, &Thing::Project(root.to_owned()));
    }

    /// Move Up and Move Down, where there is something to move past.
    pub(super) fn step_items(&self, menu: &mut Menu, computer: &str, thing: &Thing) {
        let Some(bar) = &self.bar else { return };
        let [up, down] = bar.steps(computer, thing);
        for (title, side, beside, command) in [("Move Up", "before", up, Command::MoveUp), ("Move Down", "after", down, Command::MoveDown)] {
            if let Some(beside) = beside {
                menu.keyed(title, Offer::Arrange(computer.to_owned(), Arrange::words(["order", &thing.word(), side, &beside])), command);
            }
        }
    }

    /// The keys move what the lit row of the list is of, by one.
    pub(super) fn step_in_front(&mut self, view: View, command: Command) {
        let computer = self.connection.name().to_owned();
        let Some(bar) = self.bar.as_ref().filter(|bar| bar.shows_all() && bar.picks().len() < 2) else { return self.does_not_fit(view, command) };
        let Some(thing) = bar.thing_in_front() else { return self.does_not_fit(view, command) };
        let [up, down] = bar.steps(&computer, &thing);
        let (side, beside) = if command == Command::MoveUp { ("before", up) } else { ("after", down) };
        // At the end of its row it stays where it is.
        let Some(beside) = beside else { return };
        let _ = self.arrange(view, &computer, &["order", &thing.word(), side, &beside]);
        if let Some(bar) = &mut self.bar {
            bar.show_thing(&computer, &thing);
        }
    }
}

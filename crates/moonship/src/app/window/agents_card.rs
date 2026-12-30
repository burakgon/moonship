//! The Agents page in the window: the computers it shows, and where what is
//! chosen on it goes.
use super::*;
use super::menu::{Menu, Offer};
use crate::app::agents::{Agents, Change, LeftOut, Outcome, Section, Show, Why};
use crate::app::computers::{self, Link};
use crate::app::settings_screen::{Now, Section as SettingsSection};

/// The picker's doors to the Agents page.
pub(super) enum Door {
    /// "Agents…": the page on the account.
    Agents,
    /// "New Profile…": its form, for the agent of the profile the picker
    /// opened on; the first agent where it opened on none.
    Add,
    /// "Edit Profile…", at the end of the line of what the profile starts
    /// with: the page on it, the caret in its Arguments field.
    Arguments,
}

impl Viewer {
    /// What a door of the picker opens, on the account chosen there.
    pub(super) fn agents_from_picker(&mut self, view: View, door: Door) {
        let chosen = self.agent_picker.as_ref().and_then(|picker| picker.chosen().profile);
        let opened_on = self.agent_picker.as_ref().and_then(|picker| picker.opened_on());
        self.close_agent_picker(view);
        self.open_agents(
            view,
            match door {
                Door::Agents => chosen.map_or(Show::First, Show::Account),
                Door::Add => Show::Add(opened_on),
                Door::Arguments => chosen.map_or(Show::First, Show::Arguments),
            },
        );
    }

    /// Opens the page on what `show` says; open, it goes there. Since 0.30
    /// it is Settings' Agents section.
    pub(super) fn open_agents(&mut self, view: View, show: Show) {
        if !self.main() {
            return self.have_main(view, true, move |main, view| main.open_agents(view, show));
        }
        view.request_frame();
        self.usage_popover = None;
        self.agent_picker = None;
        self.finding = None;
        if !self.screen.as_ref().is_some_and(|card| card.page(&Now { settings: &self.settings, chosen: self.remembered }, self.size, self.glyphs.scale).is_some_and(|(section, _)| section == SettingsSection::Profiles)) {
            self.settings_section(view, "agents");
        }
        if let Some(page) = &mut self.agents_card {
            page.show(show);
            return;
        }
        self.make_agents(view, show);
        self.tend_settings_pages(view);
    }

    /// The page, made anew for the computers that answer: the one in front
    /// first.
    pub(super) fn make_agents(&mut self, view: View, show: Show) {
        let mut page = Agents::new(self.agents_sections(), show);
        page.used = self.settings.usage_used;
        page.ask(&view.waker(), false);
        self.agents_card = Some(page);
        // Who is away and what goes on is known from its first moment, and
        // not once it was drawn.
        self.tend_updates(view);
        self.pressed = None;
        self.forget_pointer(view);
    }

    /// A tab for each computer that answers, the one in front first; and for
    /// one that was updating when it was lost, which tells how that went once
    /// it is back.
    pub(super) fn agents_sections(&self) -> Vec<Section> {
        let mut sections = Vec::new();
        match &self.bar {
            Some(bar) => sections.push(section(&self.connection, bar)),
            // Its list not come yet: read as it comes.
            None => sections.push(unread(&self.connection)),
        }
        let there = self.fleet.every_bar().filter(|(name, ..)| *name != self.connection.name());
        let mut others: Vec<Section> = there.map(|(_, connection, bar, _)| section(connection, bar)).collect();
        sections.iter_mut().chain(&mut others).for_each(|section| (section.lost, section.wanted) = lost(&section.connection, &self.fleet));
        others.retain(|section| !section.lost || section.goes_on());
        // This computer first among the others, as the Sidebar has it.
        others.sort_by_key(|section| section.computer != "local");
        sections.extend(others);
        sections
    }

    /// Left or Used, pressed on the page: kept, and the bar and its card say
    /// the same; said on the page where it could not be.
    fn show_limits(&mut self, view: View, used: bool) {
        let written = self.write_setting(view, "usage-shows", if used { "used" } else { "left" });
        if let Some(page) = &mut self.agents_card {
            page.used = self.settings.usage_used;
            page.shows_refused = written.err().and_then(|()| self.screen.as_ref()?.refusal().map(str::to_owned));
        }
    }

    pub(super) fn close_agents_card(&mut self, view: View) {
        // In Settings it goes with Settings.
        if self.agents_card.as_ref().is_some_and(|card| card.inside.is_some()) {
            self.close_settings(view, false);
        }
        self.agents_card = None;
        native::set_pointer(Pointer::Arrow);
        view.request_frame();
    }

    pub(super) fn agents_input(&mut self, view: View, event: &Event) -> bool {
        self.agents_event(view, event, false)
    }

    /// Sees to what a frame sees to before it draws, for what the seam says
    /// and presses to be what is on the screen.
    pub(super) fn settle_as_drawn(&mut self) {
        self.follow_plus();
        if let Some(card) = &mut self.agents_card {
            card.stand_still(self.size, self.glyphs.scale);
        }
    }

    /// An event for the page: in Settings, Settings gives it what is
    /// pressed in its place and the keys (`given`).
    pub(super) fn agents_event(&mut self, view: View, event: &Event, given: bool) -> bool {
        if matches!(event, Event::Frame) {
            self.tend_updates(view);
            return false;
        }
        let Some(card) = &mut self.agents_card else { return false };
        let inside = card.inside.is_some();
        if inside && !given && matches!(event, Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Marked { .. } | Event::Scroll(_) | Event::Copy | Event::Left | Event::Command(_)) {
            return false;
        }
        if self.sign_in_event(view, event) {
            return true;
        }
        let Some(card) = &mut self.agents_card else { return false };
        match event {
            // The panel's answer, where the page asked for it.
            Event::Folder(path) if card.asked_folder => {
                card.folder_chosen(path.clone());
                view.request_frame();
                return true;
            }
            // A program, where the page asked for one.
            Event::Files(paths) if card.asked_program => {
                card.program_chosen(paths.first().cloned(), &view.waker());
                view.request_frame();
                return true;
            }
            Event::Wake => {
                // Versions and plans come with a wake too: drawn as they do.
                card.poll(&view.waker());
                card.take_typed(view);
                self.tend_sign_in(view);
                let Some(card) = &mut self.agents_card else { return false };
                card.look(&view.waker());
                view.request_frame();
                // Of a form that was left while it was on its way.
                let refused = card.unsaid();
                if let Some((section, ids)) = card.pressed() {
                    self.update_agents(view, section, ids);
                }
                // A profile made with a sign-in of its own is signed in to.
                if let Some((section, profile)) = self.agents_card.as_mut().and_then(|card| card.signing()) {
                    self.sign_in(view, section, profile);
                }
                for why in refused {
                    self.toast_failed(view, why);
                }
                return false;
            }
            Event::Command(number) => match Command::numbered(*number) {
                Some(Command::SelectAll) => {
                    card.select_all();
                    view.request_frame();
                    return true;
                }
                Some(Command::CloseTerminal) => {
                    self.close_agents_card(view);
                    return true;
                }
                Some(Command::ClearScrollback) => return true,
                Some(Command::Bigger | Command::Smaller | Command::ActualSize) | None => return false,
                Some(_) if inside => return false,
                Some(_) => {
                    self.close_agents_card(view);
                    return false;
                }
            },
            Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Marked { .. } | Event::Scroll(_) | Event::Copy | Event::Left => {}
            Event::Drop { .. } => return true,
            _ => return false,
        }
        let outcome = card.input(view, event, self.size, self.glyphs.scale);
        self.copy_told(view, event);
        self.agents_did(view, outcome);
        true
    }

    /// A choice of the menu of a row of the page, on the computer it was
    /// opened for.
    pub(super) fn agents_row(&mut self, view: View, computer: &str, spot: crate::app::agents::Spot) {
        let Some(card) = self.agents_card.as_mut().filter(|card| card.section().is_some_and(|section| section.computer == computer)) else { return };
        let outcome = card.row_chosen(view, spot, self.size, self.glyphs.scale);
        self.agents_did(view, outcome);
        view.request_frame();
    }

    /// What the window does after what was pressed on the page.
    fn agents_did(&mut self, view: View, outcome: Outcome) {
        let Some(card) = &mut self.agents_card else { return };
        let outcome_kind = match &outcome {
            Outcome::Efforts(_) => Some(true),
            Outcome::Models(_) => Some(false),
            _ => None,
        };
        match outcome {
            Outcome::Stay => {}
            Outcome::Close => self.close_agents_card(view),
            Outcome::Refresh => card.ask(&view.waker(), true),
            Outcome::Servers => {
                let computer = card.section().map(|section| section.computer.clone());
                self.open_mcp_page(view, computer.as_deref(), crate::app::mcp_page::Show::List);
            }
            Outcome::Shows(used) => self.show_limits(view, used),
            Outcome::Row => {
                let Some(computer) = card.section().map(|section| section.computer.clone()) else { return };
                let (title, jobs) = card.row_jobs(self.size, self.glyphs.scale);
                let mut menu = Menu::new();
                menu.caption(&title);
                for (words, spot) in jobs {
                    let removes = matches!(spot, crate::app::agents::Spot::Remove(_));
                    if removes {
                        menu.rule();
                    }
                    menu.add(words, Offer::AgentRow(computer.clone(), spot));
                    if removes {
                        menu.danger();
                    }
                }
                self.offer_at(view, menu, None);
            }
            Outcome::More(under) => {
                let mut menu = Menu::new();
                // What the head had no room for, first.
                for (words, word) in card.folded_head(self.size, self.glyphs.scale) {
                    menu.add(words, Offer::AgentsHead(word));
                }
                for (words, word) in card.elsewhere_head() {
                    menu.add(words, Offer::AgentsHead(word));
                }
                menu.rule();
                if card.has_file() {
                    menu.add("Open Profiles File", Offer::AgentChange(card.tab, String::new(), Change::File));
                }
                menu.add("Set Up Your Agents…", Offer::Command(Command::SetUpAgents));
                if card.has_set_up() {
                    menu.add("Take Moonship Out of These Agents…", Offer::AgentsHead("take-away"));
                }
                self.offer_at(view, menu, Some(under));
                self.menu_to_end(under);
            }
            Outcome::Answer(section, id) => self.answer_update(view, section, id),
            Outcome::Elsewhere(under) => {
                let mut menu = Menu::new();
                for (title, computer, chosen) in card.elsewhere_places() {
                    menu.choose(title, chosen, Offer::AgentsElsewhere(computer));
                }
                self.offer_at(view, menu, Some(under));
            }
            Outcome::Page(page) => self.open(&page),
            Outcome::Moonship(names) => self.update_moonship(view, names),
            Outcome::SetUp(set) => {
                if let Some(computer) = card.section().map(|section| section.computer.clone()) {
                    self.press_set_up(view, &computer, set);
                }
            }
            Outcome::Where(under) => {
                let mut menu = Menu::new();
                for (computer, words) in card.update_places() {
                    menu.add(words, Offer::AgentsUpdate(computer));
                }
                // And why the others are not among them.
                if !card.left_out.is_empty() {
                    menu.rule();
                }
                for LeftOut { name, why } in &card.left_out {
                    let says = match why {
                        Why::Earlier | Why::Refused(_) => {
                            menu.add(format!("Update Moonship on {name}"), Offer::Moonship(name.clone()));
                            continue;
                        }
                        Why::Updates(step) => format!("Moonship on {name} · {step}"),
                        Why::Away => format!("{name} is not connected"),
                    };
                    menu.add(says, Offer::Command(Command::Computers));
                    menu.off();
                }
                self.offer_at(view, menu, Some(under));
                self.menu_to_end(under);
            }
            Outcome::Accesses(under) => {
                // The form's are said of no profile.
                let id = if card.adding.is_some() { Some(String::new()) } else { card.chosen_id().map(str::to_owned) };
                let Some(id) = id else { return };
                let mut menu = Menu::new();
                for (label, holds, value) in card.accesses() {
                    menu.choose(label, holds, Offer::AgentChange(card.tab, id.clone(), Change::Access(value)));
                }
                self.offer_at(view, menu, Some(under));
            }
            Outcome::Models(under) | Outcome::Efforts(under) => {
                let effort = matches!(outcome_kind, Some(true));
                // The form's are said of no profile.
                let id = match &card.adding {
                    Some(_) => String::new(),
                    None => match card.chosen_id() {
                        Some(id) => id.to_owned(),
                        None => return,
                    },
                };
                let mut menu = Menu::new();
                for (label, holds, value) in card.choices(effort) {
                    let change = if effort { Change::Effort(value) } else { Change::Model(value) };
                    menu.choose(label, holds, Offer::AgentChange(card.tab, id.clone(), change));
                }
                self.offer_at(view, menu, Some(under));
            }
            Outcome::SignIn(section, profile) => self.sign_in(view, section, *profile),
            // As Welcome's first step: the page goes, its Terminal in front.
            Outcome::Install(agent) => {
                self.close_agents_card(view);
                if self.open_install(view, agent) {
                    native::set_pointer(Pointer::Arrow);
                    view.request_frame();
                }
            }
            // The one picker, for what starts in the chosen profile's place.
            Outcome::Fallback(under) => {
                let picked = card.chosen_id().map(str::to_owned).and_then(|id| {
                    let section = card.section()?;
                    let now = section.profile(&id)?.fallback.clone();
                    Some((section.connection.clone(), id, now))
                });
                if let Some((connection, id, now)) = picked {
                    self.pick_fallback(view, &connection, under, &id, &now);
                }
            }
            // The system's panel; under the seam, whose `agents-folder`
            // answers as it would.
            Outcome::ChooseFolder => {
                if !self.control
                    && let Err(reason) = view.choose_folder("Choose the folder the profile signs in with", "Choose")
                {
                    card.asked_folder = false;
                    eprintln!("moonship: cannot ask for a folder: {reason}");
                }
            }
            // The same for a program, whose `agents-program` answers.
            Outcome::ChooseProgram => {
                if !self.control
                    && let Err(reason) = view.choose_files("Choose the program the profile runs", "Choose", false)
                {
                    card.asked_program = false;
                    eprintln!("moonship: cannot ask for a program: {reason}");
                }
            }
        }
    }

    /// Tells each tab of the page how the updates of its computer stand, as
    /// its list has them now: of one that keeps them, each; of an earlier
    /// one, which Terminals named for an update run there, and asks its
    /// versions anew where one of them ended, so that the page shows what it
    /// brought.
    fn tend_updates(&mut self, view: View) {
        let Some(card) = &mut self.agents_card else { return };
        let mut ended = Vec::new();
        let mut late = Vec::new();
        let mut told = Vec::new();
        let mut back = false;
        for (at, section) in card.sections.iter_mut().enumerate() {
            let there = match section.computer == self.connection.name() {
                true => self.bar.as_ref().map(|bar| (&self.connection, bar)),
                false => self.fleet.every_bar().find(|(name, ..)| *name == section.computer).map(|(_, connection, bar, _)| (connection, bar)),
            };
            // Connected anew, it is spoken to by the new way.
            if let Some((way, _)) = there.filter(|(way, _)| !way.same(&section.connection)) {
                way.go_on_from(&section.connection);
                section.connection = way.clone();
                back = true;
            }
            let (_, wanted) = lost(&section.connection, &self.fleet);
            if std::mem::replace(&mut section.wanted, wanted) != wanted && section.lost {
                view.request_frame();
            }
            let bar = there.filter(|(way, _)| !lost(way, &self.fleet).0).map(|(_, bar)| bar);
            told.push((at, bar.map(|bar| bar.updates().to_owned())));
            if section.unread
                && let Some(bar) = bar.filter(|bar| bar.projects.ready)
            {
                late.push((section.computer.clone(), bar.projects.profiles.clone(), bar.projects.versions));
            }
            let Some(bar) = bar else { continue };
            section.keeps = bar.projects.ready && bar.projects.updates;
            section.itself = bar.projects.itself;
            if section.set_up != bar.projects.set_up {
                section.set_up = bar.projects.set_up.clone();
                view.request_frame();
            }
            let mut now = updates_in(bar);
            // And those this window opened that it follows to their end.
            let followed = self.updates.get(&section.computer).map(crate::app::foot::Updates::followed).unwrap_or_default();
            now.extend(followed.into_iter().filter(|name| !now.contains(name)).collect::<Vec<_>>());
            if section.updating.iter().any(|name| !now.contains(name)) {
                ended.push(at);
            }
            section.updating = now;
        }
        for section in &mut card.sections {
            section.servers = self.mcp_page.given(&section.computer);
        }
        // What the updates of all leave out: an earlier Moonship with
        // something to update, also while that is updated itself, and who is
        // not connected.
        let machines = self.fleet.machines(&self.connection);
        let mut left = Vec::new();
        for section in &mut card.sections {
            let Some(machine) = machines.iter().find(|machine| machine.name == section.computer) else { continue };
            // Its Moonship is this one now, which tells more.
            let older = machine.older.is_some();
            back |= std::mem::replace(&mut section.older, older) && !older;
            let why = match (&machine.link, &machine.refused) {
                (Link::Placing(now), _) => Why::Updates(computers::step(*now)),
                // It has this one, whose list is still on its way.
                _ if self.fleet.brought(&machine.name) => Why::Updates(computers::step(crate::bridge::Step::Connecting)),
                (Link::Online, Some(why)) => Why::Refused(why.clone()),
                (Link::Online, None) if section.earlier() => Why::Earlier,
                _ => continue,
            };
            left.push(LeftOut { name: machine.name.clone(), why });
        }
        // One whose Moonship is updated is there, and one that was updating
        // agents when it was lost has its rows, which say so.
        let away = machines.into_iter().filter(|machine| match machine.link {
            Link::Online | Link::Incoming | Link::Known(_) => false,
            Link::Placing(_) => machine.older.is_none(),
            _ => true,
        });
        let away = away.filter(|machine| !card.sections.iter().any(|section| section.computer == machine.name && !section.going().is_empty()));
        left.extend(away.map(|machine| LeftOut { name: machine.name, why: Why::Away }));
        if card.left_out != left {
            card.left_out = left;
            view.request_frame();
        }
        for (at, told) in told {
            if card.hear(at, told.as_deref(), &view.waker()) {
                view.request_frame();
            }
        }
        for at in ended {
            card.ask_versions(at, &view.waker());
            view.request_frame();
        }
        if back {
            card.ask(&view.waker(), false);
            view.request_frame();
        }
        // The page opened before the window had read a computer's list.
        for (computer, profiles, versions) in late {
            card.read_late(&computer, profiles, versions, &view.waker());
            view.request_frame();
        }
        card.look(&view.waker());
        let due: Vec<String> = card.sections.iter_mut().filter_map(|section| std::mem::take(&mut section.servers_due).then(|| section.computer.clone())).collect();
        if !due.is_empty() {
            self.read_mcp_for_agents(view, &due);
        }
    }

    /// Brings to the front the Terminal of the update with number `id` on
    /// the computer of a tab, which nobody saw until now: it asks something.
    fn answer_update(&mut self, view: View, section: usize, id: u32) {
        let Some(computer) = self.agents_card.as_ref().and_then(|card| card.sections.get(section)).map(|section| section.computer.clone()) else { return };
        self.close_agents_card(view);
        self.show_kept_on(view, &computer, id);
    }

    /// The same of an update of the computer called `computer`, from the page
    /// Updates of Settings, which goes.
    pub(super) fn answer_there(&mut self, view: View, computer: &str, id: u32) {
        self.close_settings(view, false);
        self.show_kept_on(view, computer, id);
    }

    fn show_kept_on(&mut self, view: View, computer: &str, id: u32) {
        if computer != self.connection.name() && !self.go_to(view, computer) {
            return;
        }
        self.page_gives_way(view);
        self.show_kept(view, id);
    }

    /// Asks the computer in front to make the Terminal of its update or
    /// install with number `id` a tab, in front. Whether it was asked.
    pub(super) fn show_kept(&mut self, view: View, id: u32) -> bool {
        self.set_aside();
        let request = Request::Updates(vec!["show".into(), id.to_string()]);
        let answer = self.begin_opening(view, "the update".into(), false);
        self.opening_for(&request);
        let asked = self.requests.send((request, Some(Asker::Opened(answer)))).is_ok();
        if !asked {
            self.opening_failed(view, "Could not open terminal.");
        }
        asked
    }

    /// Which step what turns in this window is at.
    pub(super) fn turned_step(&self) -> u8 {
        if self.turning { self.step_at(Instant::now()) } else { self.stilled }
    }

    /// Updates all that is behind on one computer, chosen under the chevron.
    pub(super) fn agents_update(&mut self, view: View, computer: &str) {
        if let Some(card) = &mut self.agents_card {
            card.update_on(computer, &view.waker());
            view.request_frame();
        }
    }

    /// What Search offers of the updates: what the button of the Agents page
    /// would say, and which agents it is about; none where none is behind as
    /// far as this window has read, or where updates go on already.
    pub(super) fn search_updates(&self) -> Option<(String, String)> {
        Agents::new(self.agents_sections(), Show::First).update_offer()
    }

    /// Signs in to the profile `id` of another computer on the card of the
    /// Agents page, so that the page of its sign-in opens on this one.
    /// Whether it does: not where that is a Terminal's.
    fn sign_in_elsewhere(&mut self, view: View, computer: &str, id: &str) -> bool {
        let able = match &self.agents_card {
            Some(card) => card.signs_in(computer, id),
            None => Agents::new(self.agents_sections(), Show::First).signs_in(computer, id),
        };
        if able == Some(false) {
            return false;
        }
        if !self.main() {
            let (computer, id) = (computer.to_owned(), id.to_owned());
            self.have_main(view, true, move |main, view| {
                main.sign_in_elsewhere(view, &computer, &id);
            });
            return true;
        }
        if self.agents_card.is_none() {
            self.open_agents(view, Show::First);
        }
        if let Some(card) = &mut self.agents_card {
            match able {
                Some(_) => card.sign_in_elsewhere(computer, id),
                // The page asks its computer now.
                None => card.sign_in_due = Some((computer.to_owned(), id.to_owned())),
            }
            view.waker().wake();
        }
        view.request_frame();
        true
    }

    /// What Search says beside "Use an Account on Another Computer…": who
    /// lacks accounts of this one, empty where none does. None where there
    /// is no other computer to use one on.
    pub(super) fn search_elsewhere(&self) -> Option<String> {
        Agents::new(self.agents_sections(), Show::First).elsewhere_offer()
    }

    /// Opens the page with the card that sets accounts up on another
    /// computer.
    pub(super) fn use_account_elsewhere(&mut self, view: View) {
        if !self.main() {
            return self.have_main(view, true, move |main, view| main.use_account_elsewhere(view));
        }
        self.open_agents(view, Show::First);
        if let Some(card) = &mut self.agents_card {
            card.use_elsewhere(None, &view.waker());
        }
        view.request_frame();
    }

    /// Updates all agents that are behind, as the button of the Agents page
    /// does, which comes to the front to tell it.
    pub(super) fn update_all_agents(&mut self, view: View) {
        if !self.main() {
            return self.have_main(view, true, move |main, view| main.update_all_agents(view));
        }
        self.open_agents(view, Show::First);
        self.tend_updates(view);
        if let Some(card) = &mut self.agents_card {
            card.update_all(&view.waker());
        }
        view.request_frame();
    }

    /// Updates the agents of `ids` of a tab in a Terminal on its computer,
    /// one whose Moonship is of before 0.42.2, as their versions were just
    /// read: where agents of theirs are at work
    /// there, once the person says so.
    fn update_agents(&mut self, view: View, section: usize, ids: Vec<String>) {
        let Some(section) = self.agents_card.as_ref().and_then(|card| card.sections.get(section)) else { return };
        // One that is no longer behind, as read just now, is left out.
        let ids: Vec<String> = ids.into_iter().filter(|id| section.connection.version(id).is_none_or(|told| told.updatable())).collect();
        let profiles: Vec<&crate::app::new_tab::Profile> = ids.iter().filter_map(|id| section.profiles.iter().flatten().find(|profile| profile.id == *id)).collect();
        if profiles.is_empty() {
            view.request_frame();
            return;
        }
        let label = format!("Update {}", crate::versions::and(&profiles.iter().map(|profile| profile.title.clone()).collect::<Vec<_>>()));
        let place = section.place();
        // As many as each reading told, by agent: what they work on is not
        // claimed.
        let mut lines = Vec::new();
        for profile in &profiles {
            let agent = profile.agent.title();
            let line = match section.connection.version(&profile.id).map_or(0, |told| told.busy) {
                0 => continue,
                1 => format!("1 {agent} agent is at work on {place}."),
                n => format!("{n} {agent} agents are at work on {place}."),
            };
            if !lines.contains(&line) {
                lines.push(line);
            }
        }
        let computer = section.computer.clone();
        if lines.is_empty() {
            self.update_now(view, computer, ids, label);
            return;
        }
        use crate::app::question::{Question, Tone, Words};
        let words = Words { card: "update card", cancel: "cancel", accept: "confirm" };
        let question = Question::new(words, format!("{label} now?"), lines.into_iter().map(|line| (Tone::Busy, line)).collect(), "Update");
        self.ask(view, super::confirm::Matter::Update { computer, ids, label }, question);
    }

    /// Updates the agent of the chat of `id`, which is too old for it.
    pub(super) fn update_agent_of(&mut self, view: View, id: u32) {
        let Some(profile) = self.bar.as_ref().and_then(|bar| bar.profile_of(id)) else { return };
        let (ids, label) = (vec![profile.id.clone()], format!("Update {}", profile.title));
        self.update_now(view, self.connection.name().to_owned(), ids, label);
    }

    /// Opens on `computer` the Terminal that updates the agents of `ids`,
    /// as Sign in… opens one: the page goes, the window goes to that
    /// computer, and the Terminal opens in front, where the Terminal in
    /// front works there.
    pub(super) fn update_now(&mut self, view: View, computer: String, ids: Vec<String>, label: String) {
        self.close_agents_card(view);
        if computer != self.connection.name() && !self.go_to(view, &computer) {
            return;
        }
        self.set_aside();
        let Some(bar) = &self.bar else { return };
        let workspace = bar.tabs_go_to().cloned();
        let (_, start, env) = self.connection.shell(&self.settings);
        let argv = vec![format!("{}{}", crate::versions::UPDATE, ids.join(","))];
        let Some(request) = self.agent_request(workspace, argv, start, env) else { return };
        self.page_gives_way(view);
        let updates = label.strip_prefix("Update ").unwrap_or_default().to_owned();
        let answer = self.begin_opening_update(view, label, updates);
        self.opening_for(&request);
        if self.requests.send((request, Some(Asker::Opened(answer)))).is_err() {
            self.opening_failed(view, "Could not open terminal.");
        }
    }

    /// What the Agents page's head had no room for, chosen in its "…".
    pub(super) fn agents_head(&mut self, view: View, word: &'static str) {
        let Some(card) = &mut self.agents_card else { return };
        match card.head_chosen(word, &view.waker()) {
            Outcome::Refresh => card.ask(&view.waker(), true),
            Outcome::Moonship(names) => self.update_moonship(view, names),
            Outcome::SetUp(set) => {
                if let Some(computer) = card.section().map(|section| section.computer.clone()) {
                    self.press_set_up(view, &computer, set);
                }
            }
            _ => {}
        }
        view.request_frame();
    }

    /// What a menu of the page chose.
    pub(super) fn agent_change(&mut self, view: View, section: usize, id: String, change: Change) {
        let Some(card) = &mut self.agents_card else { return };
        if change == Change::File {
            if let Some(file) = card.sections.get(section).map(|section| section.file.clone()).filter(|file| !file.is_empty()) {
                self.open_profiles_file(view, file);
            }
            return;
        }
        card.change(section, &id, change, &view.waker());
        view.request_frame();
    }

    /// Signs in to the profile on its own computer: another computer's on
    /// the card of the page, else in a Terminal, and the page goes.
    fn sign_in(&mut self, view: View, section: usize, profile: crate::app::new_tab::Profile) {
        let Some(computer) = self.agents_card.as_ref().and_then(|card| card.sections.get(section)).map(|section| section.computer.clone()) else { return };
        if self.sign_in_elsewhere(view, &computer, &profile.id) {
            return;
        }
        self.close_agents_card(view);
        self.sign_in_there(view, &computer, &profile);
    }

    /// Signs in to a profile of `computer`: as Sign In… does, and Return on
    /// the new work page with a profile that is signed out. This computer's
    /// starts in a Terminal, where it signs in as it does by itself. Whether
    /// it goes on in one.
    pub(super) fn sign_in_on(&mut self, view: View, computer: &str, profile: &crate::app::new_tab::Profile) -> bool {
        !self.sign_in_elsewhere(view, computer, &profile.id) && self.sign_in_there(view, computer, profile)
    }

    /// Signs in to the account the chat of `id` runs with, whose turn failed
    /// for want of it: that one, its item `note`, goes on once it is through.
    pub(super) fn sign_in_for(&mut self, view: View, id: u32, note: &str) {
        let Some(profile) = self.bar.as_ref().and_then(|bar| bar.profile_of(id)).cloned() else { return };
        let route = self.connection.clone();
        self.talks.signs_in(&route, id, note, &profile.id);
        self.sign_in_on(view, route.name(), &profile);
        view.waker().wake();
    }

    /// Starts the profile in a Terminal on `computer`. Whether it did.
    pub(super) fn sign_in_there(&mut self, view: View, computer: &str, profile: &crate::app::new_tab::Profile) -> bool {
        if computer != self.connection.name() && !self.go_to(view, computer) {
            return false;
        }
        self.set_aside();
        // Claude Code begins a conversation also where nobody is signed in,
        // and asks for no login by itself.
        let said = (profile.agent == crate::agents::Agent::Claude).then_some("/login");
        self.open_profile_saying(view, None, profile, false, (&profile.model, &profile.effort), said);
        true
    }

    /// Opens this computer's file of profiles in the editor the system has
    /// for text, making it first as its Core would.
    fn open_profiles_file(&mut self, view: View, path: String) {
        let path = PathBuf::from(path);
        if !path.exists() {
            if let Some(folder) = path.parent() {
                let _ = std::fs::create_dir_all(folder);
            }
            if crate::hooks::write(&path, Some(crate::profiles::HEADER.to_owned()), true).is_err() {
                return;
            }
        }
        if self.control {
            self.opened = Some(path);
            return;
        }
        #[cfg(target_os = "macos")]
        let mut editor = std::process::Command::new("/usr/bin/open");
        #[cfg(target_os = "macos")]
        editor.arg("-t");
        #[cfg(target_os = "linux")]
        let mut editor = std::process::Command::new("xdg-open");
        if let Ok(mut open) = editor.arg(&path).spawn() {
            drop(std::thread::spawn(move || open.wait()));
        }
        view.request_frame();
    }

    pub(super) fn draw_agents_card(&self, view: View, over: &mut Vec<Mark<'_>>) {
        if let Some(card) = &self.agents_card {
            card.step.set(self.turned_step());
            let at = card.draw(self.size, self.glyphs.scale, &self.theme, over);
            view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
        }
    }

    pub(super) fn describe_agents_card(&self) -> String {
        self.agents_card.as_ref().map(|card| card.describe(self.size, self.glyphs.scale)).unwrap_or_default()
    }
}

/// The tab of the Agents page of the computer of `connection`, whose list
/// is `bar`.
pub(super) fn section(connection: &Connection, bar: &Bar) -> Section {
    let profiles = bar.projects.profiles.clone().filter(|_| bar.projects.ready);
    let mut section = unread(connection);
    section.profiles = profiles;
    section.versions = bar.projects.ready && bar.projects.versions;
    section.keeps = bar.projects.ready && bar.projects.updates;
    section.set_up = bar.projects.set_up.clone();
    section.itself = bar.projects.itself;
    section.take_updates(bar.updates());
    section.unread = !bar.projects.ready;
    section.updating = updates_in(bar);
    section
}

/// Whether nothing is heard of a computer the window heard before, for more
/// than the moment after which a way that broke is mostly there again; and
/// whether Moonship tries to reach it again by itself.
fn lost(connection: &Connection, fleet: &super::computers::Fleet) -> (bool, bool) {
    let lost = connection.retired() || connection.disconnected() && connection.stale_for(Duration::from_secs(2));
    (lost, fleet.connected(connection.name()) != Some(false))
}

/// The tab of the computer of `connection` before its list is read.
fn unread(connection: &Connection) -> Section {
    // As the list calls it.
    let here = if cfg!(target_os = "macos") { "This Mac" } else { "This computer" };
    let title = if connection.name() == "local" { here.to_owned() } else { connection.name().to_owned() };
    let mut section = Section::new(connection.name().to_owned(), title, connection.clone(), None);
    section.unread = true;
    section
}

/// What the Terminals that update agents on a computer are called after
/// "Update ", as its list has them: those that run Moonship's own program
/// and no agent, as the Core opens them for an update, until its updates
/// ended and it only waits for Return. A Terminal of the person's that
/// they named so updates nothing.
fn updates_in(bar: &Bar) -> Vec<String> {
    bar.ids()
        .into_iter()
        .filter_map(|id| bar.terminal_facts(id))
        .filter(|facts| facts.exited.is_none() && facts.program == "moonship" && facts.app.is_empty() && facts.title != crate::versions::ENDED)
        .filter_map(|facts| facts.name.strip_prefix("Update ").map(str::to_owned))
        .collect()
}

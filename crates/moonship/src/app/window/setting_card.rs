//! The settings card over the window: what it asks is written to the
//! settings file, its own line and no other, and shows at once behind it.
use super::*;
use crate::app::settings_screen::{Answer, Now, Outcome, Part, Section, SettingsScreen};
use crate::app::text_keys;

/// A card opened from Settings that stands over it: drawn over Settings
/// and its page, with the scrim of its own between, and given every event
/// before Settings. Closed (Cancel, Esc, ⌘W, or done), it leaves Settings
/// as it was, at the same section and scroll; nothing opens again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Over {
    /// Add a Computer… and a computer's Edit…, of Computers and Phones.
    Computer,
    /// A project's actions, from Edit… and + Add Action in Projects.
    Actions,
}

/// A page of Settings that went while something asked for on it was on its
/// way to its computer: kept till that answered.
pub(super) enum Left {
    Agents(Box<crate::app::agents::Agents>),
    Projects(Box<crate::app::projects_page::ProjectsPage>),
}

impl Viewer {
    /// Keeps a page of Settings that goes for as long as an answer to it is
    /// to come.
    fn leave_page(&mut self, view: View, mut left: Left) {
        match &mut left {
            Left::Agents(page) => page.leave(&view.waker()),
            Left::Projects(page) => page.leave_page(&view.waker()),
        }
        self.left_pages.push(left);
        self.tend_left_pages(view);
    }

    /// Takes in what came for the pages that went. What a computer refused
    /// is said in the window, as there is no page to say it on; one that was
    /// opened since reads what it shows again.
    fn tend_left_pages(&mut self, view: View) {
        let waker = view.waker();
        let (mut refused, mut agents, mut projects) = (Vec::new(), false, false);
        self.left_pages.retain_mut(|left| match left {
            Left::Agents(page) => {
                agents |= page.poll(&waker);
                refused.extend(page.unsaid());
                page.unanswered()
            }
            Left::Projects(page) => {
                projects |= page.poll(&waker);
                refused.extend(page.unsaid());
                page.unanswered()
            }
        });
        if let Some(page) = self.agents_card.as_mut().filter(|_| agents) {
            page.ask(&waker, false);
        }
        if let Some(page) = self.projects_page.as_mut().filter(|_| projects) {
            page.look(&waker, true);
        }
        for why in refused {
            self.toast_failed(view, why);
        }
    }

    /// The card over Settings now: one opened from Settings, still open,
    /// with Settings still there under it.
    pub(super) fn over_settings(&self) -> Option<Over> {
        let over = self.over_settings.filter(|_| self.screen.is_some())?;
        let open = match over {
            Over::Computer => self.computers.as_ref().is_some_and(|card| !card.listing()),
            Over::Actions => self.desk.page.is_some(),
        };
        open.then_some(over)
    }

    /// The card `over` opens from Settings, over it; with no Settings
    /// shown, as a card of its own, as before.
    pub(super) fn open_over_settings(&mut self, over: Over) {
        self.over_settings = self.screen.is_some().then_some(over);
    }

    /// The card over Settings closed: Settings shows again as it was left,
    /// and the page it was opened from reads again what the card changed.
    pub(super) fn back_to_settings(&mut self, view: View, over: Over) {
        self.over_settings = None;
        if over == Over::Actions
            && let Some(page) = &mut self.projects_page
        {
            page.read_actions_again(&view.waker());
        }
        self.forget_pointer(view);
        view.request_frame();
    }

    /// Draws the card over Settings, after Settings and the page it shows.
    /// The card's own scrim dims them.
    pub(super) fn draw_over_settings(&self, view: View, marks: &mut Vec<Mark<'_>>) {
        match self.over_settings() {
            Some(Over::Actions) => self.draw_actions_sheet(view, marks),
            Some(Over::Computer) => self.draw_computers_card(view, marks),
            None => {}
        }
    }
}

/// Whether Settings answers `command` itself while it shows, by what is in
/// it, by its sections or by its end. Any other takes the window.
pub(super) fn answers(command: Command) -> bool {
    use Command::*;
    matches!(command, SelectAll | Find | Settings | CloseTerminal | Shortcuts | Agents | Projects | AddRepository | Computers | ClearScrollback | Bigger | Smaller | ActualSize)
}

impl Viewer {
    /// Shows the settings card, or puts it away as the user asked.
    pub(super) fn toggle_settings(&mut self, view: View) {
        if self.screen.is_some() {
            self.close_settings(view, false);
            return;
        }
        self.pressed = None;
        self.context = None;
        // One surface at a time: Settings takes the place of a page in the
        // middle (0.31).
        self.close_middle(view);
        if let Some(bar) = &mut self.bar {
            bar.cancel_drag();
        }
        self.browser_in_settings();
        self.over_settings = None;
        let mut card = SettingsScreen::new();
        card.problems(&self.problems);
        card.set_up = crate::app::setting_up::summed(&self.set_up_machines());
        if let Some(bar) = &self.bar {
            card.used = bar.named.used;
        }
        self.screen = Some(card);
        self.forget_pointer(view);
        view.request_frame();
    }

    /// The control seam's `settings SECTION`: Settings open at a section,
    /// as a click on it in the list shows it.
    pub(super) fn settings_at(&mut self, view: View, word: &str) {
        let shown = self.settings_section(view, word);
        reply(if shown { Ok(()) } else { Err(format!("no section called {word}")) });
    }

    /// Settings, open at a section: whether there is one of that word.
    pub(super) fn settings_section(&mut self, view: View, word: &str) -> bool {
        if !self.main() {
            let word = word.to_owned();
            self.have_main(view, false, move |main, view| {
                main.settings_section(view, &word);
            });
            return true;
        }
        if self.screen.is_none() {
            self.toggle_settings(view);
        }
        let shown = self.screen.as_mut().is_some_and(|card| {
            card.keys = None;
            card.show_word(word)
        });
        view.request_frame();
        shown
    }

    /// Puts the card away, keeping what a field says. What cannot be kept
    /// keeps the card, the first time, to say why; unless something else
    /// takes the window.
    pub(super) fn close_settings(&mut self, view: View, forced: bool) {
        view.take_every_key(false);
        let Some(card) = &mut self.screen else { return };
        let kept = card.closing(&Now { settings: &self.settings, chosen: self.remembered });
        view.request_frame();
        match kept {
            Err(()) if !forced => return,
            Ok(writes) if !writes.iter().all(|(name, value)| self.write_setting(view, name, value).is_ok()) && !forced => return,
            _ => {}
        }
        self.screen = None;
        // A card that stood over it stays, as a card of its own.
        self.over_settings = None;
        // The pages it showed in its place go with it.
        self.tend_settings_pages(view);
        view.tool_tip(None);
        native::set_pointer(Pointer::Arrow);
        self.forget_pointer(view);
    }

    /// Every event for what is in front, while the card shows.
    pub(super) fn settings_input(&mut self, view: View, event: &Event) -> bool {
        if matches!(event, Event::Wake) && !self.left_pages.is_empty() {
            self.tend_left_pages(view);
        }
        // What was read beside it, and Saved once its moment is over.
        if let (Event::Wake, Some(card)) = (event, &mut self.screen) {
            if card.wake() | card.keys.as_mut().is_some_and(|page| page.wake()) {
                view.request_frame();
            }
            return false;
        }
        // The sign its search field shows goes there from everywhere in
        // Settings but a field, or a command whose keys are being set.
        if let Event::Key(key) = event
            && key.kind == Some(KeyKind::Down)
            && key.text == "/"
            && text_keys::types(key)
            && self.setting_up.is_none()
            && !self.typing()
            && let Some(card) = self.screen.as_mut().filter(|card| card.keys.is_none())
        {
            card.find();
            view.request_frame();
            return true;
        }
        // A page of Settings takes what is pressed in its place and the
        // keys; the list at the left and the crumb are Settings'.
        if self.setting_up.is_none() && self.page_input(view, event) {
            return true;
        }
        // A question asked over it comes first.
        let Some(card) = self.screen.as_mut().filter(|_| self.setting_up.is_none()) else { return false };
        match event {
            Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Marked { .. } | Event::Scroll(_) | Event::Left => {}
            Event::Drop { .. } => return true,
            // Copy is a field's while one is typed in, else the Terminal's.
            Event::Copy if !card.typing() => return false,
            Event::Copy => {
                if let Some(text) = card.selected() {
                    let _ = view.set_pasteboard_text(text);
                }
                if std::mem::take(&mut self.copy_wanted) {
                    reply_text(&view.private_pasteboard_text().unwrap_or_default());
                }
                return true;
            }
            Event::Command(number) => {
                match Command::numbered(*number) {
                    Some(Command::SelectAll) => card.select_all(),
                    Some(Command::Find) => card.find(),
                    Some(Command::Settings | Command::CloseTerminal) => self.close_settings(view, false),
                    // Its own sections, in place.
                    Some(Command::Shortcuts) => card.open_section(Section::Shortcuts),
                    Some(Command::Agents) => card.open_section(Section::Profiles),
                    Some(Command::Projects) => card.open_section(Section::Projects),
                    Some(Command::Computers) => card.open_section(Section::Computers),
                    // A history is never emptied out of sight.
                    Some(Command::ClearScrollback) => {}
                    // The page of the project it shows, or of the one in front.
                    Some(Command::AddRepository) => return false,
                    Some(Command::Bigger | Command::Smaller | Command::ActualSize) | None => return false,
                    // Anything else takes the window: `answers`.
                    Some(_) => {
                        self.close_settings(view, true);
                        return false;
                    }
                }
                view.request_frame();
                return true;
            }
            _ => return false,
        }
        let now = Now { settings: &self.settings, chosen: self.remembered };
        let Answer { writes, then } = card.input(view, event, &now, self.size, self.glyphs.scale);
        if let Event::Mouse(mouse) = event {
            self.pointer = card.pointer(&now, self.size, self.glyphs.scale, mouse.x, mouse.y);
            if mouse.kind == MouseKind::Moved {
                view.tool_tip(card.tip(&now, self.size, self.glyphs.scale, mouse.x, mouse.y));
            }
        }
        view.request_frame();
        for (name, value) in writes {
            if self.write_setting(view, name, &value).is_err() {
                return true;
            }
            // A field typed in says a moment that it was kept.
            if name == "voice-server" {
                self.voice_check(view, "server");
            }
            if let ("command" | "folder" | "voice-words" | "sound-file" | "quiet-hours" | "voice-server", Some(card)) = (name, &mut self.screen) {
                card.saved(name);
                view.waker().wake_after(crate::app::card::SAVED_FOR + std::time::Duration::from_millis(5));
            }
        }
        match then {
            Outcome::Stay => {}
            Outcome::Close => self.close_settings(view, false),
            Outcome::Menu(part, under) => self.settings_menu(view, part, under),
            Outcome::Stands(page) => self.page_used(view, page),
            Outcome::Agents => self.ask_about_agents(view),
            Outcome::Play => self.play_alert(alerts::Sound::Done),
            Outcome::File => self.open_settings_file(view),
            Outcome::CheckUpdates => self.handle(view, Event::Command(Command::CheckForUpdates as isize)),
            Outcome::Licences => self.open_licences(view),
            Outcome::VoiceTest => self.voice_test(view),
            Outcome::VoiceModel => self.voice_model(view),
            Outcome::VoiceWants(under) => self.voice_wanted(view, under),
            Outcome::VoiceForget(i) => self.voice_forget(view, i),
        }
        true
    }

    /// Writes a setting to the file, its own line and no other, and applies
    /// what the file says then. Why it could not is said on the card.
    pub(super) fn write_setting(&mut self, view: View, name: &'static str, value: &str) -> Result<(), ()> {
        // A key is kept where keys are, never in the file; a model named by
        // hand is the service's, in the file's own line of models.
        if name.starts_with("voice-key") {
            self.voice_key(view, name, value);
            return Ok(());
        }
        if name.starts_with("voice-model-") {
            return self.voice_named_model(view, name, value);
        }
        let written = match settings::path() {
            Some(path) => settings::write_setting(&path, name, value).map_err(|problem| problem.briefly()),
            None => Err("there is no home folder to keep a settings file in".into()),
        };
        match written {
            Ok(text) => {
                let (settings, problems) = Settings::parse(&text, &self.settings);
                self.problems = problems;
                self.apply(view, settings);
                self.place();
                view.request_frame();
                Ok(())
            }
            Err(why) => {
                if let Some(card) = &mut self.screen {
                    card.refuse(name, why);
                }
                view.request_frame();
                Err(())
            }
        }
    }

    /// Opens the settings file in the editor the system has for text,
    /// making it first.
    pub(super) fn open_settings_file(&mut self, view: View) {
        let Some(path) = settings::path() else { return };
        if let Err(reason) = settings::make(&path, &self.settings) {
            if let Some(card) = &mut self.screen {
                card.refuse("", reason.briefly());
            }
            return;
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
        match editor.arg(&path).spawn() {
            // Waited for, so that it leaves nothing behind.
            Ok(mut open) => drop(std::thread::spawn(move || open.wait())),
            Err(e) => {
                if let Some(card) = &mut self.screen {
                    card.refuse("", format!("the settings file could not be opened ({e})"));
                }
            }
        }
        view.request_frame();
    }

    /// The licences Moonship and what it is made with are under, in the
    /// browser the system has.
    fn open_licences(&mut self, view: View) {
        const LICENCES: &str = "https://github.com/burakgon/moonship/blob/main/LICENSE";
        if self.control {
            self.opened = Some(PathBuf::from(LICENCES));
            return;
        }
        let opener = if cfg!(target_os = "macos") { "/usr/bin/open" } else { "xdg-open" };
        if let Ok(mut open) = std::process::Command::new(opener).arg(LICENCES).spawn() {
            drop(std::thread::spawn(move || open.wait()));
        }
        view.request_frame();
    }

    /// Draws the card, and tells an input method where its caret is.
    pub(super) fn draw_settings(&self, view: View, marks: &mut Vec<Mark<'_>>) {
        let Some(card) = &self.screen else { return };
        let now = Now { settings: &self.settings, chosen: self.remembered };
        if let Some(at) = card.draw(&now, self.size, self.glyphs.scale, &self.theme, marks) {
            view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
        }
        // Keyboard Shortcuts in its place.
        if let Some(page) = card.keys.as_ref().filter(|page| page.embedded)
            && let Some(at) = self.draw_shortcuts(page, marks)
        {
            view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
        }
    }

    /// The section Settings shows where it is a page of its own, and the
    /// place it has for it.
    pub(super) fn settings_page(&self) -> Option<(Section, crate::app::settings_screen::Place)> {
        let now = Now { settings: &self.settings, chosen: self.remembered };
        self.screen.as_ref()?.page(&now, self.size, self.glyphs.scale)
    }

    /// What is pressed in a page's place, and every key, go to the page
    /// Settings shows: whether it took the event.
    fn page_input(&mut self, view: View, event: &Event) -> bool {
        let Some((section, place)) = self.settings_page() else { return false };
        // Settings' own: the list, the search, the crumb's words and Esc.
        let area = crate::app::sidebar::Rect { x: place.from, width: place.to - place.from, height: place.head, ..place.area };
        let below = crate::app::sidebar::Rect { y: place.area.y + place.head, height: place.area.height - place.head, ..place.area };
        let outside = match event {
            Event::Mouse(mouse) => !area.contains(mouse.x, mouse.y) && !below.contains(mouse.x, mouse.y),
            Event::Scroll(scroll) => !below.contains(scroll.x, scroll.y),
            _ => false,
        };
        let pressed = matches!(event, Event::Mouse(mouse) if mouse.kind == MouseKind::Down);
        if let Some(card) = self.screen.as_mut().filter(|_| pressed) {
            if !outside {
                // The search has the keys until the page is pressed, and the
                // press is the page's: it is not lost.
                card.leave_search();
            } else if let Some(page) = &mut card.keys {
                // Keys being set are let go by a press on Settings' own, as
                // by one elsewhere on their page.
                page.let_go();
                view.take_every_key(false);
            }
        }
        let settings_has_keys = self.screen.as_ref().is_some_and(SettingsScreen::searching);
        // The pointer moving off the page is the page's too: its hover
        // goes, and a list kept still under it moves again.
        if outside && matches!(event, Event::Mouse(mouse) if mouse.kind == MouseKind::Moved) {
            match section {
                Section::Shortcuts => drop(self.shortcuts_input(view, event)),
                Section::Profiles => drop(self.agents_event(view, event, true)),
                Section::Projects => drop(self.projects_event(view, event, true)),
                Section::Computers => drop(self.computers_event(view, event, true)),
                Section::Updates => drop(self.updates_input(view, event)),
                Section::Browser => drop(self.browser_page_input(view, event)),
                Section::Mcp => drop(self.mcp_page_input(view, event)),
                Section::Plugins => drop(self.plugins_input(view, event)),
                _ => {}
            }
            return false;
        }
        if outside || settings_has_keys {
            return false;
        }
        match section {
            Section::Shortcuts => self.shortcuts_input(view, event),
            Section::Profiles => self.agents_event(view, event, true),
            Section::Projects => self.projects_event(view, event, true),
            Section::Computers => self.computers_event(view, event, true),
            Section::Updates => self.updates_input(view, event),
            Section::Browser => self.browser_page_input(view, event),
            Section::Mcp => self.mcp_page_input(view, event),
            Section::Plugins => self.plugins_input(view, event),
            _ => false,
        }
    }

    /// Opens the page of the section Settings shows in its place, and puts
    /// away one it no longer shows: called before each frame.
    pub(super) fn tend_settings_pages(&mut self, view: View) {
        // New work's defaults, as Settings holds them, for every start.
        let agent = self.settings.new_work_agent.clone();
        let agent = match agent.as_str() {
            "" => None,
            "terminal" => Some(String::new()),
            _ => Some(agent),
        };
        let folder = match self.settings.new_work_place.as_str() {
            "folder" => Some(true),
            "branch" => Some(false),
            _ => None,
        };
        crate::app::new_tab::set_defaults(agent, folder);
        // What Settings › New Work shows: this computer's projects, what
        // each sets of its own, and its profiles.
        if let Some(bar) = &self.bar {
            let last = bar.projects.last_start.as_ref();
            let mut projects: Vec<(String, String, Option<String>, Option<bool>)> = Vec::new();
            for ws in bar.projects.mains() {
                if projects.iter().any(|(root, ..)| *root == ws.root) {
                    continue;
                }
                let own = last.and_then(|last| last.always(&ws.root)).map(str::to_owned);
                let place = last.and_then(|last| last.always_in_folder(&ws.root));
                projects.push((ws.root.clone(), bar.called(&ws.root, &ws.project), own, place));
            }
            let profiles = bar.projects.profiles.as_deref().unwrap_or_default().iter().filter(|profile| !profile.hidden).map(|profile| (profile.id.clone(), profile.title.clone())).collect();
            crate::app::settings_screen::tell_work(projects, profiles, &self.settings);
        }
        let shown = self.settings_page().map(|(section, _)| section);
        let place = self.settings_page().map(|(_, place)| place);
        // Agents: made in its place, kept as its place moves, and put away
        // where Settings shows another section.
        match (self.agents_card.as_ref().map(|card| card.inside.is_some()), shown == Some(Section::Profiles)) {
            (None, true) => {
                self.make_agents(view, crate::app::agents::Show::First);
                if let Some(card) = &mut self.agents_card {
                    card.inside = place;
                }
            }
            (Some(_), true) => {
                if let Some(card) = &mut self.agents_card {
                    card.inside = place;
                    card.used = self.settings.usage_used;
                    card.stand_still(self.size, self.glyphs.scale);
                }
            }
            (Some(true), false) => {
                if let Some(page) = self.agents_card.take() {
                    self.leave_page(view, Left::Agents(Box::new(page)));
                }
            }
            _ => {}
        }
        // Computers and Phones, the same.
        match (self.computers.as_ref().map(|card| card.inside.is_some()), shown == Some(Section::Computers)) {
            (None, true) => self.open_computers(view, None),
            (Some(_), true) => {
                if let Some(card) = &mut self.computers {
                    card.inside = place;
                }
            }
            // What was written for a new computer is there again next time.
            (Some(true), false) => {
                if let Some(card) = self.computers.take() {
                    self.computer_draft = card.into_draft();
                }
            }
            _ => {}
        }
        self.tend_network(view);
        // Updates, the same.
        self.tend_updates_page(view, place.filter(|_| shown == Some(Section::Updates)));
        // Browser Profiles, the same.
        self.tend_browser_in_settings(view, shown == Some(Section::Browser), place);
        // MCP Servers, the same, but that it is kept.
        self.tend_mcp_in_settings(view, place.filter(|_| shown == Some(Section::Mcp)));
        // Plugins, the same.
        self.tend_plugins_page(view, place.filter(|_| shown == Some(Section::Plugins)));
        // Projects, the same.
        match (self.projects_page.as_ref().map(|page| page.inside.is_some()), shown == Some(Section::Projects)) {
            (None, true) => self.open_projects(view, crate::app::projects_page::Pick::All, None),
            (Some(_), true) => {
                if let Some(page) = &mut self.projects_page {
                    page.inside = place;
                }
            }
            (Some(true), false) => {
                if let Some(page) = self.projects_page.take() {
                    self.leave_page(view, Left::Projects(Box::new(page)));
                }
            }
            _ => {}
        }
        if let Some(card) = &mut self.screen {
            match (card.keys.as_ref().map(|page| page.embedded), shown == Some(Section::Shortcuts)) {
                (None | Some(false), true) => {
                    let mut page = crate::app::shortcuts_page::ShortcutsPage::new(true);
                    page.embedded = true;
                    card.keys = Some(page);
                }
                (Some(true), false) => card.keys = None,
                _ => {}
            }
            // Its head stands in Settings' head row, as its place moves.
            if let Some(page) = card.keys.as_mut().filter(|page| page.embedded) {
                page.head = place.map(|place| place.head_rect(self.glyphs.scale));
            }
        }
    }

    pub(super) fn describe_settings(&self) -> String {
        let keys = self.screen.as_ref().and_then(|card| card.keys.as_ref()).map(|page| page.describe(&crate::app::shortcuts::now(), self.settings.ghostty_keys, self.shortcuts_card(page), self.glyphs.scale));
        if let Some(keys) = keys.clone().filter(|_| self.settings_page().is_none()) {
            return keys;
        }
        let now = Now { settings: &self.settings, chosen: self.remembered };
        let mut said = self.screen.as_ref().map(|card| card.describe(&now, self.size, self.glyphs.scale)).unwrap_or_default();
        said += &keys.unwrap_or_default();
        said
    }

    /// The menu of a control, ticked where it holds.
    pub(super) fn settings_choices(&mut self, part: Part) -> Vec<(String, bool, &'static str, String)> {
        if part == Part::Writer {
            return self.writer_choices();
        }
        let now = Now { settings: &self.settings, chosen: self.remembered };
        self.screen.as_mut().map(|card| card.menu(part, &now)).unwrap_or_default()
    }

    /// What a choice of a Settings menu does, said under its name: the
    /// sentence its row no longer says.
    pub(super) fn settings_choice_line(&self, part: Part, value: &str) -> Option<String> {
        crate::app::settings_screen::choice_line(part, value)
    }
}

//! A project's page: its tabs under its head (New Work, Repositories where it
//! has several, Setup with what is copied into new workspaces, Variables,
//! Actions, Git Hooks, Cleanup, Name and Mark), each value of New Work marked as the
//! project's own, with Reset, or all projects'. What each repository has of
//! its own stands under its name where a project has several.
use super::super::{About, All, Asked, Control, Holds, Ink, Its, Listed, ProjectsPage, Section, Told, size, words};
use super::{Act, CONTROL, FIELD, Form, Layout, Look, Outcome, Part, Spot, wide};
use crate::app::{glyphs::Style, page, projects::GONE, shipping::short, sidebar::Rect, text_field::visible};
use desktop::window::Waker;

/// The tabs of a project's page: the word the seam and its menu use, and
/// the words on it.
pub(super) const TABS: [(&str, &str); 8] = [
    ("new-work", "New Work"),
    ("repositories", "Repositories"),
    ("setup", "Setup"),
    ("variables", "Variables"),
    ("actions", "Actions"),
    ("git-hooks", "Git Hooks"),
    ("cleanup", "Cleanup"),
    ("name-and-mark", "Name and Mark"),
];

impl ProjectsPage {
    /// Whether the tab of its repositories stands with the others: where a
    /// project has several or its folder holds more of them, and once it is
    /// asked for, as from the menu bar. The row has no room for all eight, and
    /// a project of one repository has nothing to see there.
    fn shows_repositories(&self, section: &Section, root: &str) -> bool {
        let holds = section.holds.get(root).and_then(|holds| holds.as_ref().ok());
        self.tab_shown() == "repositories" || section.listed(root).is_some_and(Listed::several) || holds.is_some_and(|holds| holds.unread || !holds.found.is_empty())
    }

    /// The tabs under a project's head, each by its place in [`TABS`], with how
    /// many variables and actions it has, and how many repositories where they
    /// are several.
    pub(super) fn part_tabs(&self, section: &Section, root: &str) -> (Vec<usize>, Vec<page::Tab<'static>>) {
        let several = self.shows_repositories(section, root);
        let repositories = section.listed(root).filter(|listed| listed.several()).map_or(0, |listed| listed.repositories.len());
        let variables = section.told.get(root).map_or(0, |told| told.variables.len());
        let actions = match section.actions.get(root) {
            Some(Ok(told)) => told.actions.list.iter().filter(|action| !action.setup()).count(),
            _ => 0,
        };
        let count = |n: usize| (n > 0).then(|| u32::try_from(n).unwrap_or(u32::MAX));
        let tab = |(at, &(key, words)): (usize, &(&str, &'static str))| {
            let count = match key {
                "repositories" => count(repositories),
                "variables" => count(variables),
                "actions" => count(actions),
                _ => None,
            };
            (at, page::Tab { words, count, bad: false })
        };
        TABS.iter().enumerate().filter(|(_, (key, _))| several || *key != "repositories").map(tab).unzip()
    }

    /// The tabs with no room in their row, for its "…": their words and
    /// the word that shows each.
    pub(super) fn folded_tabs(&self, layout: &Layout) -> Vec<(String, &'static str)> {
        let Some(row) = &layout.parts_row else { return Vec::new() };
        row.tabs_folded.iter().filter_map(|&at| TABS.get(*layout.tabs_at.get(at)?)).map(|&(key, words)| (words.to_owned(), key)).collect()
    }

    /// The word of the tab that shows.
    pub(in super::super) fn tab_shown(&self) -> &'static str {
        TABS.get(self.showing).map_or("", |(word, _)| word)
    }

    /// Shows the tab at `at`, from its top.
    pub(super) fn show_tab(&mut self, at: usize, waker: &Waker) {
        if at < TABS.len() {
            self.showing = at;
            self.detail_top = 0.;
            (self.hover, self.taking_out, self.offers) = (None, None, false);
            self.look_each(false, waker);
        }
    }

    /// Shows the tab `key` names ("setup", …), from its top.
    pub fn show_named(&mut self, key: &str, waker: &Waker) {
        if let Some(at) = TABS.iter().position(|(word, _)| *word == key) {
            self.show_tab(at, waker);
        }
    }

    /// What a tab is about, over what it holds.
    fn about_line(form: &mut Form, words: &str) {
        form.words(words, Ink::Secondary, Style::Message, 2);
        form.y += form.px(4.);
    }

    /// "From all projects", or "Set for orbit" with Reset, at the right of
    /// a control, or under it.
    pub(super) fn mark(form: &mut Form, r: Rect, own: bool, name: &str, reset: Spot) {
        let mark = if own { format!("Set for {}", visible(name)) } else { "From all projects".to_owned() };
        let w = wide(Style::Note, &mark, form.scale) + form.px(2.);
        let after = if own { wide(Style::Entry, "Reset", form.scale) + form.px(8. + 24.) } else { 0 };
        let at = form.beside(r, 12., w + after);
        form.push(Part::Words(mark, if own { Ink::Label } else { Ink::Tertiary }, Style::Note), Rect { width: at.width - after, ..at });
        if own {
            form.button(reset, "Reset", Look::Quiet, at.x + at.width - after + form.px(8.), at.y);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn work_parts(&self, form: &mut Form, section: &Section, root: &str, listed: &Listed, told: &Told, all: &All, about: &About) {
        let name = listed.name.as_str();
        match self.tab_shown() {
            // Who starts it, where it goes, what its branch is.
            "new-work" => {
                if section.starts.is_some() {
                    self.default_rows(form, section, Some((root, name)), listed.branches());
                }
                // Each row says what it does in its tip; the branch's name
                // is said once, under them.
                let r = form.tight("Folder", FIELD - 80., self.refusal(&super::super::key_of(Control::Workspaces)));
                self.field(form, Control::Workspaces, all.workspaces_place(), r);
                if listed.branches() {
                    let pattern = self.fields.get(&Control::Branch).map(|field| field.value.trim().to_owned()).filter(|typed| !typed.is_empty()).unwrap_or_else(|| all.branch_pattern().to_owned());
                    let user = if about.user.is_empty() { &all.user } else { &about.user };
                    let r = form.tight("Branch name", 200., self.refusal(&super::super::key_of(Control::Branch)));
                    self.field(form, Control::Branch, all.branch_pattern(), r);
                    let shift = if self.state_of(&super::super::key_of(Control::Branch)).is_some() { form.px(84.) } else { 0 };
                    Self::mark(form, Rect { width: r.width + shift, ..r }, told.branch.is_some(), name, Spot::Act(Act::ResetBranch));
                    let each = listed.each();
                    let line = |form: &mut Form| {
                        let (x, w) = form.column();
                        form.y += form.px(2.);
                        for line in super::lines_of(&super::branch_line(&pattern, user), Style::Note, w, form.most(3), form.scale) {
                            form.push(Part::Words(line, Ink::Secondary, Style::Note), Rect { x, y: form.y, width: w, height: form.px(17.) });
                            form.y += form.px(17.);
                        }
                    };
                    match each.as_slice() {
                        [one] => {
                            self.start_row(form, section, 0, one, "Starts from", name);
                            line(form);
                        }
                        // Each from a branch of its own, by its name.
                        all => {
                            line(form);
                            form.caption("Starts From");
                            let names: Vec<String> = all.iter().map(|one| visible(&one.name)).collect();
                            for ((at, one), name) in (0..).zip(all).zip(&names) {
                                self.start_row(form, section, at, one, &short(name, names.iter().map(String::as_str)), &one.name);
                            }
                        }
                    }
                }
            }
            "repositories" => self.repository_parts(form, section, listed),
            // The command, and what comes along, of each repository.
            "setup" => {
                Self::about_line(form, "What a new workspace needs before the agent starts.");
                let each = listed.each();
                for (at, one) in (0..).zip(&each) {
                    let named = !one.name.is_empty();
                    if named {
                        form.caption(&visible(&one.name));
                    }
                    if one.missing {
                        form.words(GONE, Ink::Blocked, Style::Message, 1);
                        continue;
                    }
                    let its = section.told.get(&one.folder).zip(section.about.get(&one.folder));
                    let (told, about) = match its {
                        _ if one.folder == root => (told.clone(), about.clone()),
                        Some((told, Ok(about))) => (told.clone(), about.clone()),
                        Some((_, Err(why))) => {
                            form.words(why, Ink::Blocked, Style::Message, 3);
                            continue;
                        }
                        None => {
                            form.words("Reading its settings…", Ink::Tertiary, Style::Message, 1);
                            continue;
                        }
                    };
                    self.setup_rows(form, section, at, &one.folder);
                    form.words("Copied into new workspaces", Ink::Label, Style::Quiet, 1);
                    form.y -= form.px(4.);
                    // Said once, of all of them.
                    if at == 0 {
                        form.words("Folders Git ignores are not in a new workspace. Copy them, or link to this one: point at Copy and Link to read what each does.", Ink::Secondary, Style::Note, 2);
                    }
                    self.along_parts(form, at, one, &told, &about);
                    if usize::from(at) + 1 == each.len() {
                        form.words("Files that .worktreeinclude names are copied as well.", Ink::Tertiary, Style::Note, 1);
                    }
                }
            }
            "variables" => {
                let words = format!("Given to every Terminal, agent and action of {}. Codex’s commands have them in a chat, but not in a Terminal.", visible(name));
                form.words(&words, Ink::Secondary, Style::Message, 3);
                form.y += form.px(4.);
                self.env_parts(form);
            }
            "actions" => self.action_parts(form, section, root, name),
            "git-hooks" => {
                let each = listed.each();
                if let [one] = each.as_slice() {
                    return self.hook_parts(form, section, 0, one);
                }
                form.words("A repository’s own hooks and Git settings may run programs when Moonship commits or pushes. The Changes panel asks before the first time.", Ink::Secondary, Style::Message, 3);
                for (at, one) in (0..).zip(&each) {
                    form.caption(&visible(&one.name));
                    self.hook_parts(form, section, at, one);
                }
            }
            "cleanup" => {
                Self::about_line(form, "When a workspace is proposed to go, and what can go now.");
                self.rule_rows(form, all, Some(told));
                self.cleanup_box(form, section, Some(root), name);
            }
            // Its name, colour and mark.
            _ => self.name_parts(form, root, listed, told),
        }
    }

    /// The branch new work starts from in one repository: a menu of its
    /// branches, whether it is the project's own choice, and Reset.
    fn start_row(&self, form: &mut Form, section: &Section, at: u16, one: &Its, label: &str, name: &str) {
        let key = self.key_in("start", &one.folder);
        let told = section.told.get(&one.folder);
        if one.missing || told.is_none() {
            let r = form.tight(label, FIELD, None);
            let (words, ink) = if one.missing { (GONE, Ink::Blocked) } else { ("Reading its settings…", Ink::Tertiary) };
            form.push(Part::Words(words.into(), ink, Style::Message), r);
            return;
        }
        let own = told.map(|told| told.start.clone()).unwrap_or_default();
        let default = section.about.get(&one.folder).and_then(|about| about.as_ref().ok()).map(|about| about.default.clone()).filter(|default| !default.is_empty());
        let start = if own.is_empty() { format!("{} (its default)", default.unwrap_or_else(|| "its default branch".to_owned())) } else { own.clone() };
        let r = form.tight(label, f64::from(crate::app::look::select_wide(&start, form.scale)) / form.scale, self.refusal(&key));
        form.push(Part::Select(Spot::Start(at), start), r);
        let shift = if let Some(state) = self.state_of(&key) {
            form.push(state, form.state(r));
            form.px(84.)
        } else {
            0
        };
        Self::mark(form, Rect { width: r.width + shift, ..r }, !own.is_empty(), name, Spot::Act(Act::ResetStart(at)));
    }

    /// The repositories an agent of the project gets: its own first, and each
    /// other with ×; those its folder holds besides, to add; and any other.
    fn repository_parts(&self, form: &mut Form, section: &Section, listed: &Listed) {
        Self::about_line(form, "An agent gets all of them. A new branch is made in each, and each has its own pull request.");
        if !section.several {
            let there = if section.connection.remote() { visible(&section.title) } else { "this computer".to_owned() };
            form.words(&format!("Update Moonship on {there} to have several repositories in a project."), Ink::Secondary, Style::Message, 2);
            return;
        }
        let holds = section.holds.get(&listed.root);
        // Until they are read, those the list has.
        let known = Holds { all: if listed.branches() { listed.each() } else { Vec::new() }, ..Holds::default() };
        let its = match holds {
            Some(Ok(holds)) => holds,
            _ => &known,
        };
        for one in &its.all {
            let words = if one.name.is_empty() { folder_name(&one.folder) } else { &one.name };
            let line = if one.missing { Err(format!("Its folder is not there: {}", section.shown(&one.folder))) } else { Ok(section.shown(&one.folder)) };
            let own = one.folder == listed.root;
            let asks = self.taking_out.as_ref() == Some(&one.folder);
            let end = if own { Part::Words("The project’s own".into(), Ink::Tertiary, Style::Note) } else { Part::Cross(Spot::TakeOut(one.folder.clone())) };
            Self::repository_row(form, words, line, end);
            if asks {
                form.y -= form.px(4.);
                form.words("Take it out of this project? Press × again. Nothing on the disk changes.", Ink::Secondary, Style::Note, 2);
                if !self.unsaved_there.is_empty() {
                    form.y -= form.px(4.);
                    form.words(&self.unsaved_there, Ink::Blocked, Style::Note, 3);
                }
            }
        }
        match holds {
            None => return form.words("Reading its repositories…", Ink::Tertiary, Style::Message, 1),
            Some(Err(why)) => return form.words(why, Ink::Blocked, Style::Message, 3),
            Some(Ok(_)) => {}
        }
        if its.unread {
            return form.words("The list of repositories could not be read. It was left as it is.", Ink::Blocked, Style::Message, 2);
        }
        let count = its.found.len();
        if its.all.is_empty() {
            let said = match count {
                0 => "No Git repository is in this project now.".to_owned(),
                1 => "1 repository is in this folder.".to_owned(),
                n => format!("{n} repositories are in this folder."),
            };
            form.words(&said, Ink::Label, Style::Message, 1);
        }
        if count > 0 {
            form.caption("Found in This Folder");
            for folder in &its.found {
                let add = Part::Button(Spot::Act(Act::AddRepository(Some(folder.clone()))), "Add".into(), Look::Plain);
                Self::repository_row(form, folder_name(folder), Ok(section.shown(folder)), add);
            }
            form.y += form.px(4.);
        }
        let (x, y) = (form.x, form.y);
        form.button(Spot::Act(Act::AddRepository(None)), ADD_REPOSITORY, Look::Plain, x, y);
        form.y += form.px(CONTROL + 8.);
    }

    /// A repository: its name, its folder under it, or that it is gone, and
    /// what is done with it at the end; under both where the name has too
    /// little room beside it.
    fn repository_row(form: &mut Form, name: &str, line: Result<String, String>, end: Part) {
        let y = form.y;
        let end_w = match &end {
            Part::Words(words, _, style) => wide(*style, words, form.scale) + form.px(2.),
            Part::Button(_, words, _) => wide(Style::Entry, words, form.scale) + form.px(24.),
            _ => form.px(28.),
        };
        let beside = form.w - end_w - form.px(12.);
        let under = beside < form.px(100.);
        let room = if under { form.w } else { beside };
        let (line, ink) = line.map_or_else(|gone| (gone, Ink::Blocked), |folder| (crate::app::look::fit_path(&folder, Style::Note, room, form.scale), Ink::Tertiary));
        form.push(Part::Words(fit_words(&visible(name), Style::Quiet, room, form.scale), Ink::Label, Style::Quiet), Rect { x: form.x, y, width: room, height: form.px(18.) });
        form.push(Part::Words(line, ink, Style::Note), Rect { x: form.x, y: y + form.px(18.), width: room, height: form.px(15.) });
        let at = Rect { x: if under { form.x } else { form.x + form.w - end_w }, y: y + form.px(if under { 38. } else { 3. }), width: end_w, height: form.px(CONTROL) };
        form.push(end, at);
        form.y = y + form.px(if under { 76. } else { 42. });
    }

    /// × of a repository, pressed: asked first, then done by the window.
    pub(super) fn take_out(&mut self, folder: String) -> Outcome {
        if self.taking_out.as_ref() != Some(&folder) {
            (self.taking_out, self.unsaved_there) = (Some(folder), String::new());
            return Outcome::Stay;
        }
        self.taking_out = None;
        match self.one_in(&folder) {
            Some((listed, one)) => Outcome::TakeOut(listed.root.clone(), one.clone()),
            None => Outcome::Stay,
        }
    }

    /// The repository in `folder`, and the project shown that has it.
    fn one_in(&self, folder: &str) -> Option<(&Listed, &Its)> {
        let listed = self.shown()?;
        let told = self.section()?.holds.get(&listed.root).and_then(|holds| holds.as_ref().ok()).map_or(&listed.repositories, |holds| &holds.all);
        Some((listed, told.iter().find(|one| one.folder == folder)?))
    }

    /// The repository whose × asks, by its id.
    pub fn asks_to_take_out(&self) -> Option<&str> {
        Some(&self.one_in(self.taking_out.as_deref()?)?.1.id)
    }

    /// What of it is not saved or not sent in any window, for the question to
    /// say before it goes.
    pub fn tell_unsaved(&mut self, there: String) {
        self.unsaved_there = there;
    }

    /// The setup command, and whether the agent waits for it.
    fn setup_rows(&self, form: &mut Form, section: &Section, at: u16, folder: &str) {
        let key = self.key_in("setup", folder);
        let setup = section.setups.get(folder);
        let (on, from) = match setup {
            Some(Ok(Some((_, on, from)))) => (*on, from.clone()),
            _ => (false, String::new()),
        };
        let line = match setup {
            None => "Reading the setup…".to_owned(),
            Some(Err(why)) => why.clone(),
            Some(Ok(None)) => "Runs once in each new workspace, in its folder, before the agent starts: as pnpm install. Empty runs nothing.".to_owned(),
            Some(Ok(Some(_))) if !from.is_empty() => format!("Runs once in each new workspace, in its folder. Proposed by {from}; it runs only once ticked."),
            Some(Ok(Some(_))) => "Runs once in each new workspace, in its folder. Unticked, it does not run.".to_owned(),
        };
        // The field leaves room for the tick, and for Saved beside it;
        // where that leaves it too little, the tick is under it.
        let words = "The agent waits for it";
        let w = wide(Style::Quiet, words, form.scale) + form.px(30.);
        let (_, column) = form.column();
        let room = f64::from(column - w - form.px(14. + 84.)) / form.scale;
        let r = form.row("Setup command", if room < 160. { FIELD } else { (FIELD - 60.).min(room) }, CONTROL, self.says(&key, line));
        self.field(form, Control::Setup(at), "pnpm install", r);
        if matches!(setup, Some(Ok(Some(_)))) {
            let place = form.beside(r, if self.state_of(&key).is_some() { 84. } else { 14. }, w);
            form.push(Part::Check(Spot::SetupOn(at), on, words.into()), place);
        }
    }

    /// Ticked, the setup runs before the agent; unticked, not at all.
    pub(super) fn setup_on(&mut self, at: u16, waker: &Waker) {
        let Some(one) = self.nth_of(at) else { return };
        let Some(Ok(Some((command, on, _)))) = self.section().and_then(|section| section.setups.get(&one.folder)).cloned() else { return };
        let change = if on { vec!["--off".to_owned()] } else { vec!["--on".to_owned(), command] };
        self.send_setup(&one.folder, change, waker);
    }

    /// Keeps the setup command typed: empty takes the setup away.
    pub(in super::super) fn keep_setup(&mut self, at: u16, waker: &Waker) -> bool {
        let Some(one) = self.nth_of(at) else { return true };
        let control = Control::Setup(at);
        let typed = self.fields.get(&control).map(|field| field.value.trim().to_owned()).unwrap_or_default();
        if self.filled.get(&control).is_some_and(|filled| *filled == typed) {
            return true;
        }
        self.filled.insert(control, typed.clone());
        let change = if typed.is_empty() { vec!["--clear".to_owned()] } else { vec!["--set".to_owned(), typed] };
        self.send_setup(&one.folder, change, waker);
        true
    }

    fn send_setup(&mut self, folder: &str, change: Vec<String>, waker: &Waker) {
        let Some(whose) = self.whose(folder) else { return };
        let saved = self.key_in("setup", folder);
        self.on_way.insert(self.of(&saved));
        if self.refused.as_ref().is_some_and(|(key, _)| *key == saved) {
            self.refused = None;
        }
        let mut args = words(&["setup", folder]);
        args.extend(change);
        self.ask(self.tab, Asked::SetupChange(whose), args, waker);
    }

    /// The project's actions: name, command, key and Edit…; what its files
    /// propose with Add Both; Add Action.
    fn action_parts(&self, form: &mut Form, section: &Section, root: &str, name: &str) {
        let told = section.actions.get(root);
        let shared = matches!(told, Some(Ok(told)) if told.actions.list.iter().any(|a| a.shared()));
        Self::about_line(form, if shared { "Saved in the repository · shared" } else { "Kept on this computer" });
        let told = match told {
            None => {
                form.words("Reading its actions…", Ink::Tertiary, Style::Message, 1);
                return;
            }
            Some(Err(why)) => {
                form.words(why, Ink::Blocked, Style::Message, 3);
                return;
            }
            Some(Ok(told)) => told,
        };
        let editable = section.here;
        if told.broken && !told.file.is_empty() {
            form.words(&format!("{} cannot be read: its actions are left out, and nothing is written over it.", told.file), Ink::Blocked, Style::Note, 2);
        }
        let list: Vec<_> = told.actions.list.iter().filter(|action| !action.setup()).collect();
        if list.is_empty() {
            form.words(&format!("{} has no action yet. An action is a command run with a press or a key: Dev, Test, Lint.", visible(name)), Ink::Secondary, Style::Message, 2);
        }
        let edit_w = wide(Style::Entry, "Edit…", form.scale) + form.px(24.);
        for action in list {
            let y = form.y;
            let name_w = form.px(120.);
            form.push(Part::Words(action.name.clone(), Ink::Label, Style::Quiet), Rect { x: form.x, y, width: name_w, height: form.px(CONTROL) });
            let key = told.actions.key_of(action);
            let key_words = if key > 0 { crate::app::actions::page::key_words(key) } else { String::new() };
            let key_w = if key_words.is_empty() { 0 } else { wide(Style::Note, &key_words, form.scale) + form.px(12.) };
            let end = form.x + form.w - if editable { edit_w + form.px(8.) } else { 0 };
            let command_x = form.x + name_w + form.px(8.);
            let command_w = (end - key_w - command_x - form.px(8.)).max(0);
            // Where its command has no room beside it, it is under the name.
            let under = command_w < form.px(90.);
            let at = if under { Rect { x: form.x, y: y + form.px(CONTROL - 6.), width: form.w, height: form.px(18.) } } else { Rect { x: command_x, y, width: command_w, height: form.px(CONTROL) } };
            let command = action.command.lines().next().unwrap_or_default().to_owned();
            form.push(Part::Words(fit_words(&command, Style::Mono, at.width, form.scale), Ink::Secondary, Style::Mono), at);
            if key_w > 0 {
                form.push(Part::Words(key_words, Ink::Secondary, Style::Note), Rect { x: end - key_w, y, width: key_w, height: form.px(CONTROL) });
            }
            if editable {
                form.button(Spot::Act(Act::EditAction(action.id.clone())), "Edit…", Look::Quiet, form.x + form.w - edit_w, y);
            }
            form.y += form.px(if under { CONTROL + 6. + 14. } else { CONTROL + 6. });
        }
        let found: Vec<_> = told.proposed.iter().filter(|proposal| !told.actions.list.iter().any(|action| action.command == proposal.command)).collect();
        if !found.is_empty() {
            let from = found.first().map(|p| p.from.clone()).unwrap_or_default();
            let names: Vec<String> = found.iter().map(|p| p.name.clone()).collect();
            let words = match found.len() {
                1 => "Add It".to_owned(),
                2 => "Add Both".to_owned(),
                n => format!("Add All {n}"),
            };
            let bw = wide(Style::Entry, &words, form.scale) + form.px(24.);
            let y = form.y;
            let room = form.w - bw - form.px(12.);
            form.push(Part::Words(fit_words(&format!("Found in {from}: {}", names.join(", ")), Style::Message, room, form.scale), Ink::Secondary, Style::Message), Rect { x: form.x, y, width: room, height: form.px(CONTROL) });
            let r = form.button(Spot::Act(Act::AddFound), &words, Look::Plain, form.x + form.w - bw, y);
            if self.under_way("actions:add") {
                form.push(Part::Spinner, Rect { x: r.x - form.px(24.), width: form.px(16.), ..r });
            }
            form.y += form.px(CONTROL + 6.);
        }
        if let Some((key, why)) = &self.refused
            && key == "actions:add"
        {
            form.words(why, Ink::Blocked, Style::Note, 2);
        }
        if editable {
            let y = form.y;
            form.button(Spot::Act(Act::AddAction), "+ Add Action", Look::Plain, form.x, y);
            form.y += form.px(CONTROL + 8.);
        } else {
            form.words(&format!("Actions of a project on {} are edited in a window of that computer.", section.title), Ink::Tertiary, Style::Note, 2);
        }
    }

    /// Edit… and Add Action: the Edit Actions sheet, of a project of the
    /// computer in front, on the action or on a new one.
    pub(super) fn actions_outcome(&self, chosen: crate::app::actions::page::Chosen) -> Outcome {
        let Some(root) = self.root() else { return Outcome::Stay };
        let Some(listed) = self.section().filter(|section| section.here).and_then(|section| section.listed(root)) else { return Outcome::Stay };
        Outcome::Actions(root.to_owned(), listed.name.clone(), chosen)
    }

    /// Keeps each proposal the project's files make, one after another: a
    /// refusal of one holds back none of the others.
    pub(super) fn add_found(&mut self, waker: &Waker) {
        let Some(root) = self.root().map(str::to_owned) else { return };
        let Some(Ok(told)) = self.section().and_then(|section| section.actions.get(&root)).cloned() else { return };
        let found: Vec<_> = told.proposed.iter().filter(|proposal| !told.actions.list.iter().any(|action| action.command == proposal.command)).cloned().collect();
        if found.is_empty() {
            return;
        }
        let Some(connection) = self.section().map(|section| section.connection.clone()) else { return };
        self.on_way.insert(self.of("actions:add"));
        self.refused = None;
        let (tx, waker, at) = (self.tx.clone(), waker.clone(), self.tab);
        let _ = std::thread::Builder::new().name("projects-actions".into()).spawn(move || {
            let mut refused = None;
            for proposal in found {
                let mut args = vec!["actions".to_owned(), root.clone()];
                args.extend(crate::app::actions::page::Page::adding(&proposal, None));
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                if let Err(why) = crate::app::projects::request(&connection, &args) {
                    refused.get_or_insert(why);
                }
            }
            // What the project says now, also after a refusal.
            let mut said = crate::app::projects::request(&connection, &["actions", &root]);
            if let Some(why) = refused {
                let _ = tx.send(super::super::Answer { section: at, asked: Asked::Actions(root.clone()), said });
                said = Err(why);
            }
            if tx.send(super::super::Answer { section: at, asked: Asked::ActionsAdd(root), said }).is_ok() {
                waker.wake();
            }
        });
    }

    /// Git hooks in plain words: whether a repository's own programs run,
    /// which, and the way back to asking. What holds for each of several is
    /// said once over all of them.
    fn hook_parts(&self, form: &mut Form, section: &Section, at: u16, one: &Its) {
        let (several, stopping) = (!one.name.is_empty(), self.key_in("stop-allowing", &one.folder));
        match section.programs.get(&one.folder) {
            _ if one.missing => form.words(GONE, Ink::Blocked, Style::Message, 1),
            None => form.words("Reading what this repository runs…", Ink::Tertiary, Style::Message, 1),
            Some(allowed) if allowed.is_empty() && several => form.words("Moonship runs none of its own hooks or Git programs.", Ink::Secondary, Style::Message, 2),
            Some(allowed) if allowed.is_empty() => {
                form.words("Moonship runs none of this repository’s own hooks or Git programs. Where a step needs one, the Changes panel asks first.", Ink::Secondary, Style::Message, 3);
            }
            Some(allowed) => {
                let said = if several { "You allowed its hooks and Git programs." } else { "This repository’s hooks and Git settings may run programs when Moonship commits or pushes. You allowed them." };
                form.words(said, Ink::Secondary, Style::Message, 3);
                let mut next = form.x;
                let open = self.what_runs == Some(at);
                form.flow(&mut next, Spot::Act(Act::StopAllowing(at)), "Ask Again Before Running Them", Look::Plain);
                let words = if open { "Hide What Runs" } else { "What Runs…" };
                let what = form.flow(&mut next, Spot::Act(Act::WhatRuns(at)), words, Look::Quiet);
                if self.under_way(&stopping) {
                    form.push(Part::Spinner, Rect { x: what.x + what.width + form.px(8.), width: form.px(16.), ..what });
                }
                form.y += form.px(CONTROL + 8.);
                let keys: Vec<String> = allowed.iter().map(|(key, _)| crate::review::ship::shown(key)).collect();
                form.words(&keys.join(" · "), Ink::Tertiary, Style::Note, 3);
                if open {
                    for (key, value) in allowed {
                        let shown = format!("{} = {}", crate::review::ship::shown(key), crate::review::ship::shown(value));
                        form.words(&shown, Ink::Label, Style::Code, 64);
                    }
                }
                if let Some((key, why)) = &self.refused
                    && *key == stopping
                {
                    form.words(why, Ink::Blocked, Style::Message, 3);
                }
            }
        }
    }

    /// What can go now, of one project or of all, with Review….
    pub(super) fn cleanup_box(&self, form: &mut Form, section: &Section, of: Option<&str>, name: &str) {
        let (count, bytes, more) = cleanup_of(section, of);
        let said = match (&section.can_go, count) {
            (None, _) => "Looking for workspaces that can go…".to_owned(),
            (Some(Err(why)), _) => why.clone(),
            (Some(Ok(_)), 0) => format!("No workspace of {} can go now.", visible(name)),
            (Some(Ok(_)), 1) => format!("1 workspace of {} can go · {}", visible(name), size(bytes, more)),
            (Some(Ok(_)), n) => format!("{n} workspaces of {} can go · {}", visible(name), size(bytes, more)),
        };
        let bw = wide(Style::Entry, "Review…", form.scale) + form.px(24.);
        let y = form.y + form.px(4.);
        let room = form.w - bw - form.px(24.);
        form.push(Part::Ground, Rect { x: form.x, y, width: form.w, height: form.px(CONTROL + 16.) });
        form.push(Part::Words(fit_words(&said, Style::Message, room, form.scale), if count > 0 { Ink::Label } else { Ink::Secondary }, Style::Message), Rect { x: form.x + form.px(12.), y: y + form.px(8.), width: room, height: form.px(CONTROL) });
        let act = if of.is_some() { Act::CleanUp } else { Act::CleanUpAll };
        form.button(Spot::Act(act), "Review…", Look::Plain, form.x + form.w - bw - form.px(8.), y + form.px(8.));
        form.y = y + form.px(CONTROL + 16. + 12.);
    }

    /// The "…" of a project's head: each choice and what it does, a rule
    /// where the word is empty. Where it is first, what it is, what is
    /// done to it, and Remove last.
    pub fn more_menu(&self) -> Vec<(String, &'static str)> {
        let Some(root) = self.root() else { return Vec::new() };
        let Some(section) = self.section() else { return Vec::new() };
        let mut out = Vec::new();
        if section.here && !section.connection.remote() {
            out.push((if cfg!(target_os = "macos") { "Show in Finder" } else { "Show in File Manager" }.to_owned(), "reveal"));
            out.push((String::new(), ""));
        }
        let about = section.about.get(root).and_then(|about| about.as_ref().ok());
        let listed = section.listed(root);
        // The window puts the projects it could have in its place.
        if section.several {
            out.push((ADD_REPOSITORY.to_owned(), "add-repository"));
        }
        if about.is_some_and(|about| !about.missing && about.remote.is_empty() && about.gh) && listed.is_some_and(|listed| listed.git) {
            let several = listed.filter(|listed| listed.several());
            let own = several.and_then(|listed| Some((listed, listed.repositories.iter().find(|one| one.folder == listed.root)?)));
            let named = |(listed, own): (&Listed, &Its)| format!("Publish {} to GitHub…", short(&own.name, listed.repositories.iter().map(|one| &*one.name)));
            out.push((own.map_or_else(|| "Publish to GitHub…".to_owned(), named), "publish"));
        }
        // Where its computer keeps them (0.31).
        if let Some(told) = section.told.get(root) {
            if let Some(pinned) = told.pinned {
                out.push((if pinned { "Unpin" } else { "Pin to Top" }.to_owned(), "pin"));
            }
            if let Some(archived) = told.archived {
                out.push((if archived { "Restore" } else { "Archive" }.to_owned(), "archive"));
            }
        }
        out.push(("Clean Up Workspaces…".to_owned(), "clean-up"));
        out.push((String::new(), ""));
        out.push(("Remove from Moonship…".to_owned(), "remove"));
        out
    }

    /// A choice of the "…" menu, of the head's "…" or of the tabs' "…".
    /// Remove from Moonship… is asked in a question over the page.
    pub fn more_chosen(&mut self, word: &str, waker: &Waker) -> Outcome {
        if word == "add" {
            self.choose(super::super::Pick::Add, waker);
            return Outcome::Stay;
        }
        if let Some(at) = TABS.iter().position(|(key, _)| *key == word) {
            self.show_tab(at, waker);
            return Outcome::Stay;
        }
        let Some(root) = self.root().map(str::to_owned) else { return Outcome::Stay };
        match word {
            "reveal" => Outcome::Reveal(root),
            "publish" => self.act(Act::Publish, waker),
            "clean-up" => self.act(Act::CleanUp, waker),
            "remove" => self.act(Act::Remove, waker),
            "pin" => self.act(Act::Pin, waker),
            "archive" => self.act(Act::Archive, waker),
            _ => Outcome::Stay,
        }
    }
}

const ADD_REPOSITORY: &str = "Add Repository…";

fn folder_name(folder: &str) -> &str {
    folder.trim_end_matches('/').rsplit('/').next().unwrap_or(folder)
}

/// What can go of a project (or of all): how many, how much room, whether
/// there is more than was counted.
pub(super) fn cleanup_of(section: &Section, of: Option<&str>) -> (usize, u64, bool) {
    let Some(Ok(cleanup)) = &section.can_go else { return (0, 0, false) };
    let items = cleanup.items.iter().filter(|gone| !gone.why.is_empty() && of.is_none_or(|root| gone.root == root));
    items.fold((0, 0, false), |(n, bytes, more), gone| (n + 1, bytes.saturating_add(gone.bytes), more || gone.more))
}

/// Words cut with "…" where they do not fit `room`.
pub(super) fn fit_words(words: &str, style: Style, room: i32, scale: f64) -> String {
    if wide(style, words, scale) <= room {
        return words.to_owned();
    }
    let mut out = String::new();
    for c in words.chars() {
        out.push(c);
        if wide(style, &format!("{out}…"), scale) > room {
            out.pop();
            break;
        }
    }
    format!("{}…", out.trim_end())
}

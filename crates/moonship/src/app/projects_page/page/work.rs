//! A project's page as 0.31 draws it: a jump row under its head, then New
//! work, Setup (with what is copied into new workspaces), Variables,
//! Actions, Git hooks, Cleanup and Remove, each value of New work marked as
//! the project's own, with Reset, or all projects'.
use super::super::{About, All, Asked, Control, Ink, Listed, ProjectsPage, Section, Told, size, words};
use super::{Act, CONTROL, FIELD, Form, Layout, Look, Outcome, Part, Spot, wide};
use crate::app::{glyphs::Style, sidebar::Rect, text_field::visible};
use desktop::window::Waker;

/// The jump row's sections: the word on it, and the caption it goes to.
const JUMPS: [(&str, &str); 6] = [("new-work", "New work"), ("setup", "Setup"), ("variables", "Variables"), ("actions", "Actions"), ("git-hooks", "Git hooks"), ("cleanup", "Cleanup")];

impl ProjectsPage {
    /// The row under a project's head that goes to each of its sections,
    /// with how many variables and actions it has.
    pub(super) fn jump_row(&self, form: &mut Form, section: &Section, root: &str) {
        let variables = section.told.get(root).map_or(0, |told| told.variables.len());
        let actions = match section.actions.get(root) {
            Some(Ok(told)) => told.actions.list.iter().filter(|action| !action.setup()).count(),
            _ => 0,
        };
        let mut x = form.x;
        let y = form.y;
        let ground = Rect { x, y, width: form.w, height: form.px(CONTROL + 4.) };
        form.push(Part::Ground, ground);
        x += form.px(2.);
        for (key, title) in JUMPS {
            let words = match key {
                "variables" if variables > 0 => format!("{title} {variables}"),
                "actions" if actions > 0 => format!("{title} {actions}"),
                _ => title.to_owned(),
            };
            let width = wide(Style::Quiet, &words, form.scale) + form.px(22.);
            if x + width > ground.x + ground.width - form.px(2.) {
                break;
            }
            form.push(Part::Segment(Spot::Jump(key), words, false), Rect { x, y: y + form.px(2.), width, height: form.px(CONTROL) });
            x += width;
        }
        form.y += form.px(CONTROL + 4. + 6.);
    }

    /// Scrolls the page so that the section `key` names stands at its top.
    pub(super) fn jump(&mut self, key: &str, layout: &Layout) {
        let Some((_, title)) = JUMPS.iter().find(|(word, _)| *word == key) else { return };
        self.jump_to(title, layout);
    }

    fn jump_to(&mut self, title: &str, layout: &Layout) {
        let Some(r) = layout.parts.iter().find(|(part, _)| matches!(part, Part::Caption(words) if words == title)).map(|(_, r)| *r) else { return };
        let scale = layout.scale.max(0.5);
        let by = f64::from(r.y - layout.detail_view.y) / scale - 12.;
        let room = f64::from((layout.detail_full - layout.detail_view.height).max(0)) / scale;
        self.detail_top = (self.detail_top + by).clamp(0., room);
        self.hover = None;
    }

    /// A caption, and what its section is about at its right.
    fn caption_aside(form: &mut Form, title: &str, aside: &str) {
        form.caption(title);
        let caption = form.parts.iter().rev().find(|(part, _)| matches!(part, Part::Caption(_))).map(|(_, r)| *r);
        if let Some(r) = caption {
            let room = form.w - wide(Style::Headline, title, form.scale) - form.px(16.);
            if room > form.px(120.) {
                let words = fit_words(aside, Style::Note, room, form.scale);
                form.push(Part::Aside(words), Rect { x: r.x + r.width - room, width: room, ..r });
            }
        }
    }

    /// "From all projects", or "Set for orbit" with Reset, at the right of
    /// a control.
    fn mark(form: &mut Form, r: Rect, own: bool, name: &str, reset: Spot) {
        let mark = if own { format!("Set for {}", visible(name)) } else { "From all projects".to_owned() };
        let x = r.x + r.width + form.px(12.);
        let w = wide(Style::Note, &mark, form.scale) + form.px(2.);
        form.push(Part::Words(mark, if own { Ink::Label } else { Ink::Tertiary }, Style::Note), Rect { x, width: w, ..r });
        if own {
            form.button(reset, "Reset", Look::Quiet, x + w + form.px(8.), r.y);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn work_parts(&self, form: &mut Form, section: &Section, root: &str, listed: &Listed, told: &Told, all: &All, about: &About) {
        let name = listed.name.as_str();
        // New work: who starts it, where it goes, what its branch is.
        Self::caption_aside(form, "New work", &format!("Where a new workspace of {} goes, and who starts in it.", visible(name)));
        if section.starts.is_some() {
            self.default_rows(form, Some((root, name)), listed.git);
        }
        let line = format!("New workspaces’ folders go in here. Empty follows all projects: {}.", all.workspaces_place());
        let r = form.row("Folder", FIELD - 120., CONTROL, self.says(&super::super::key_of(Control::Workspaces), line));
        self.field(form, Control::Workspaces, all.workspaces_place(), r);
        if listed.git {
            let pattern = self.fields.get(&Control::Branch).map(|field| field.value.trim().to_owned()).filter(|typed| !typed.is_empty()).unwrap_or_else(|| all.branch_pattern().to_owned());
            let user = if about.user.is_empty() { &all.user } else { &about.user };
            let r = form.row("Branch name", 220., CONTROL, self.says(&super::super::key_of(Control::Branch), super::branch_line(&pattern, user)));
            self.field(form, Control::Branch, all.branch_pattern(), r);
            let shift = if self.state_of(&super::super::key_of(Control::Branch)).is_some() { form.px(84.) } else { 0 };
            Self::mark(form, Rect { width: r.width + shift, ..r }, told.branch.is_some(), name, Spot::Act(Act::ResetBranch));
            let default = if about.default.is_empty() { "its default branch".to_owned() } else { about.default.clone() };
            let start = if told.start.is_empty() { format!("{default} (its default)") } else { told.start.clone() };
            let r = form.row("Starts from", 220., CONTROL, self.says("start", "The branch new work begins from, as it is on its remote where it has one.".into()));
            form.push(Part::Select(Spot::Start, start), r);
            let shift = if let Some(state) = self.state_of("start") {
                form.push(state, Rect { x: r.x + r.width + form.px(10.), y: r.y, width: crate::app::card::saved_wide(form.scale), height: r.height });
                form.px(84.)
            } else {
                0
            };
            Self::mark(form, Rect { width: r.width + shift, ..r }, !told.start.is_empty(), name, Spot::Act(Act::ResetStart));
        }
        // Setup: the command, and what comes along.
        Self::caption_aside(form, "Setup", "What a new workspace needs before the agent starts.");
        self.setup_rows(form, section, root);
        form.words("Copied into new workspaces", Ink::Label, Style::Quiet, 1);
        form.y -= form.px(4.);
        form.words("Folders Git ignores are not in a new workspace. Copy them, or link to this one: point at Copy and Link to read what each does.", Ink::Secondary, Style::Note, 2);
        self.along_parts(form, told, about);
        // Variables.
        Self::caption_aside(form, "Variables", &format!("Given to every Terminal, agent and action of {}.", visible(name)));
        self.env_parts(form);
        // Actions.
        self.action_parts(form, section, root, name);
        // Git hooks.
        self.hook_parts(form, section, root);
        // Cleanup.
        Self::caption_aside(form, "Cleanup", "When a workspace is proposed to go, and what can go now.");
        self.rule_rows(form, all, Some(told));
        self.cleanup_box(form, section, Some(root), name);
        // Its name, colour and mark.
        self.name_parts(form, root, listed, told);
        // Archived, it leaves the lists; or removed from Moonship (0.31).
        form.caption("Archive or remove");
        if let Some(archived) = told.archived {
            let y = form.y;
            let words = if archived { format!("Unarchive {}", visible(name)) } else { format!("Archive {}", visible(name)) };
            form.button(Spot::Act(Act::Archive), &words, Look::Plain, form.x, y);
            form.y += form.px(CONTROL + 8.);
            let line = if archived { "Archived: it is out of the list and the Sidebar. Its folder and workspaces stayed." } else { "It leaves the list and the Sidebar. Its folder and workspaces stay; Show brings it back." };
            form.words(line, Ink::Secondary, Style::Note, 2);
            form.y += form.px(6.);
        }
        if self.removing {
            form.words(&format!("Remove {} from Moonship?", visible(name)), Ink::Label, Style::Quiet, 1);
            form.words("Moonship forgets this project, its rows in the list and its settings here.", Ink::Secondary, Style::Message, 2);
            let y = form.y;
            let cancel = form.button(Spot::Act(Act::Cancel), "Cancel", Look::Plain, form.x, y);
            let remove = form.button(Spot::Act(Act::RemoveNow), "Remove", Look::Danger, cancel.x + cancel.width + form.px(8.), y);
            if self.on_way.contains("remove") {
                form.push(Part::Spinner, Rect { x: remove.x + remove.width + form.px(8.), width: form.px(16.), ..remove });
            }
        } else {
            let y = form.y;
            form.button(Spot::Act(Act::Remove), "Remove from Moonship…", Look::Plain, form.x, y);
        }
        form.y += form.px(CONTROL + 8.);
        form.words("It does not delete the folder or its workspaces.", Ink::Secondary, Style::Note, 1);
        if let Some((key, why)) = &self.refused
            && key == "remove"
        {
            form.words(why, Ink::Blocked, Style::Message, 3);
        }
    }

    /// The setup command, and whether the agent waits for it.
    fn setup_rows(&self, form: &mut Form, section: &Section, root: &str) {
        let setup = section.setups.get(root);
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
        // The field leaves room for the tick, and for Saved beside it.
        let words = "The agent waits for it";
        let w = wide(Style::Quiet, words, form.scale) + form.px(30.);
        let (_, column) = form.column();
        let room = f64::from(column - w - form.px(14. + 84.)) / form.scale;
        let r = form.row("Setup command", (FIELD - 60.).min(room.max(160.)), CONTROL, self.says("setup", line));
        self.field(form, Control::Setup, "pnpm install", r);
        if matches!(setup, Some(Ok(Some(_)))) {
            let x = r.x + r.width + form.px(if self.state_of("setup").is_some() { 84. } else { 14. });
            form.push(Part::Check(Spot::SetupOn, on, words.into()), Rect { x, y: r.y, width: w, height: r.height });
        }
    }

    /// Ticked, the setup runs before the agent; unticked, not at all.
    pub(super) fn setup_on(&mut self, waker: &Waker) {
        let Some(root) = self.root().map(str::to_owned) else { return };
        let Some(Ok(Some((command, on, _)))) = self.section().and_then(|section| section.setups.get(&root)).cloned() else { return };
        let change = if on { vec!["--off".to_owned()] } else { vec!["--on".to_owned(), command] };
        self.send_setup(root, change, waker);
    }

    /// Keeps the setup command typed: empty takes the setup away.
    pub(in super::super) fn keep_setup(&mut self, waker: &Waker) -> bool {
        let Some(root) = self.root().map(str::to_owned) else { return true };
        let typed = self.fields.get(&Control::Setup).map(|field| field.value.trim().to_owned()).unwrap_or_default();
        if self.filled.get(&Control::Setup).is_some_and(|filled| *filled == typed) {
            return true;
        }
        self.filled.insert(Control::Setup, typed.clone());
        let change = if typed.is_empty() { vec!["--clear".to_owned()] } else { vec!["--set".to_owned(), typed] };
        self.send_setup(root, change, waker);
        true
    }

    fn send_setup(&mut self, root: String, change: Vec<String>, waker: &Waker) {
        self.on_way.insert("setup".into());
        if self.refused.as_ref().is_some_and(|(key, _)| key == "setup") {
            self.refused = None;
        }
        let mut args = words(&["setup", &root]);
        args.extend(change);
        self.ask(self.tab, Asked::SetupChange(root), args, waker);
    }

    /// The project's actions: name, command, key and Edit…; what its files
    /// propose with Add both; Add action.
    fn action_parts(&self, form: &mut Form, section: &Section, root: &str, name: &str) {
        let told = section.actions.get(root);
        let shared = matches!(told, Some(Ok(told)) if told.actions.list.iter().any(|a| a.shared()));
        Self::caption_aside(form, "Actions", if shared { "Saved in the repository · shared" } else { "Kept on this computer" });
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
            let command = action.command.lines().next().unwrap_or_default().to_owned();
            form.push(Part::Words(fit_words(&command, Style::Mono, command_w, form.scale), Ink::Secondary, Style::Mono), Rect { x: command_x, y, width: command_w, height: form.px(CONTROL) });
            if key_w > 0 {
                form.push(Part::Words(key_words, Ink::Secondary, Style::Note), Rect { x: end - key_w, y, width: key_w, height: form.px(CONTROL) });
            }
            if editable {
                form.button(Spot::Act(Act::EditAction(action.id.clone())), "Edit…", Look::Quiet, form.x + form.w - edit_w, y);
            }
            form.y += form.px(CONTROL + 6.);
        }
        let found: Vec<_> = told.proposed.iter().filter(|proposal| !told.actions.list.iter().any(|action| action.command == proposal.command)).collect();
        if !found.is_empty() {
            let from = found.first().map(|p| p.from.clone()).unwrap_or_default();
            let names: Vec<String> = found.iter().map(|p| p.name.clone()).collect();
            let words = match found.len() {
                1 => "Add it".to_owned(),
                2 => "Add both".to_owned(),
                n => format!("Add all {n}"),
            };
            let bw = wide(Style::Entry, &words, form.scale) + form.px(24.);
            let y = form.y;
            let room = form.w - bw - form.px(12.);
            form.push(Part::Words(fit_words(&format!("Found in {from}: {}", names.join(", ")), Style::Message, room, form.scale), Ink::Secondary, Style::Message), Rect { x: form.x, y, width: room, height: form.px(CONTROL) });
            let r = form.button(Spot::Act(Act::AddFound), &words, Look::Plain, form.x + form.w - bw, y);
            if self.on_way.contains("actions:add") {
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
            form.button(Spot::Act(Act::AddAction), "+ Add action", Look::Plain, form.x, y);
            form.y += form.px(CONTROL + 8.);
        } else {
            form.words(&format!("Actions of a project on {} are edited in a window of that computer.", section.title), Ink::Tertiary, Style::Note, 2);
        }
    }

    /// Edit… and Add action: the Edit Actions sheet, of a project of the
    /// computer in front, on the action or on a new one.
    pub(super) fn actions_outcome(&self, chosen: crate::app::actions::page::Chosen) -> Outcome {
        let Some(root) = self.root() else { return Outcome::Stay };
        let Some(listed) = self.section().filter(|section| section.here).and_then(|section| section.listed(root)) else { return Outcome::Stay };
        Outcome::Actions(root.to_owned(), listed.name.clone(), listed.workspace.clone(), chosen)
    }

    /// Keeps each proposal the project's files make, one after another.
    pub(super) fn add_found(&mut self, waker: &Waker) {
        let Some(root) = self.root().map(str::to_owned) else { return };
        let Some(Ok(told)) = self.section().and_then(|section| section.actions.get(&root)).cloned() else { return };
        let found: Vec<_> = told.proposed.iter().filter(|proposal| !told.actions.list.iter().any(|action| action.command == proposal.command)).cloned().collect();
        if found.is_empty() {
            return;
        }
        let Some(connection) = self.section().map(|section| section.connection.clone()) else { return };
        self.on_way.insert("actions:add".into());
        self.refused = None;
        let (tx, waker, at) = (self.tx.clone(), waker.clone(), self.tab);
        let _ = std::thread::Builder::new().name("projects-actions".into()).spawn(move || {
            let mut last = Err("Nothing was added.".to_owned());
            for proposal in found {
                let mut args = vec!["actions".to_owned(), root.clone()];
                args.extend(crate::app::actions::page::Page::adding(&proposal, None));
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                last = crate::app::projects::request(&connection, &args);
                if last.is_err() {
                    break;
                }
            }
            // What the project says now, also after a refusal.
            let now = crate::app::projects::request(&connection, &["actions", &root]);
            let said = match (last, now) {
                (Err(why), _) => Err(why),
                (Ok(_), now) => now,
            };
            if tx.send(super::super::Answer { section: at, asked: Asked::ActionsAdd(root), said }).is_ok() {
                waker.wake();
            }
        });
    }

    /// Git hooks in plain words: whether this repository's own programs
    /// run, which, and the way back to asking.
    fn hook_parts(&self, form: &mut Form, section: &Section, root: &str) {
        form.caption("Git hooks");
        let allowed = section.programs.get(root);
        match allowed {
            None => form.words("Reading what this repository runs…", Ink::Tertiary, Style::Message, 1),
            Some(allowed) if allowed.is_empty() => {
                form.words("Moonship runs none of this repository’s own hooks or Git programs. Where a step needs one, the Changes panel asks first.", Ink::Secondary, Style::Message, 3);
            }
            Some(allowed) => {
                form.words("This repository’s hooks and Git settings may run programs when Moonship commits or pushes. You allowed them.", Ink::Secondary, Style::Message, 3);
                let y = form.y;
                let stop = form.button(Spot::Act(Act::StopAllowing), "Ask again before running them", Look::Plain, form.x, y);
                // Beside it where it fits, else under it.
                let words = if self.what_runs { "Hide what runs" } else { "What runs…" };
                let beside = stop.x + stop.width + form.px(8.);
                let (x, y) = if beside + wide(Style::Entry, words, form.scale) + form.px(24. + 24.) <= form.x + form.w {
                    (beside, y)
                } else {
                    form.y += form.px(CONTROL + 6.);
                    (form.x, form.y)
                };
                let what = form.button(Spot::Act(Act::WhatRuns), words, Look::Quiet, x, y);
                if self.on_way.contains("stop-allowing") {
                    form.push(Part::Spinner, Rect { x: what.x + what.width + form.px(8.), width: form.px(16.), ..what });
                }
                form.y += form.px(CONTROL + 8.);
                let keys: Vec<String> = allowed.iter().map(|(key, _)| crate::review::ship::shown(key)).collect();
                form.words(&keys.join(" · "), Ink::Tertiary, Style::Note, 3);
                if self.what_runs {
                    for (key, value) in allowed {
                        let shown = format!("{} = {}", crate::review::ship::shown(key), crate::review::ship::shown(value));
                        form.words(&shown, Ink::Label, Style::Code, 64);
                    }
                }
                if let Some((key, why)) = &self.refused
                    && key == "stop-allowing"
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

    /// The "…" of a project's head: each choice and what it does.
    pub fn more_menu(&self) -> Vec<(String, &'static str)> {
        let Some(root) = self.root() else { return Vec::new() };
        let Some(section) = self.section() else { return Vec::new() };
        let mut out = Vec::new();
        if section.here && !section.connection.remote() {
            out.push((if cfg!(target_os = "macos") { "Show in Finder" } else { "Show in File Manager" }.to_owned(), "reveal"));
        }
        let about = section.about.get(root).and_then(|about| about.as_ref().ok());
        let git = section.listed(root).is_some_and(|listed| listed.git);
        if about.is_some_and(|about| !about.missing && about.remote.is_empty() && about.gh) && git {
            out.push(("Publish to GitHub…".to_owned(), "publish"));
        }
        // Where its computer keeps them (0.31).
        if let Some(told) = section.told.get(root) {
            if let Some(pinned) = told.pinned {
                out.push((if pinned { "Unpin" } else { "Pin to the Top of the List" }.to_owned(), "pin"));
            }
            if let Some(archived) = told.archived {
                out.push((if archived { "Unarchive" } else { "Archive" }.to_owned(), "archive"));
            }
        }
        out.push(("Clean Up Workspaces…".to_owned(), "clean-up"));
        out.push(("Remove from Moonship…".to_owned(), "remove"));
        out
    }

    /// A choice of the "…" menu; what it opened is brought into view.
    pub fn more_chosen(&mut self, word: &str, waker: &Waker, size: (usize, usize), scale: f64) -> Outcome {
        let Some(root) = self.root().map(str::to_owned) else { return Outcome::Stay };
        let outcome = match word {
            "reveal" => return Outcome::Reveal(root),
            "publish" => self.act(Act::Publish, waker),
            "clean-up" => self.act(Act::CleanUp, waker),
            "remove" => self.act(Act::Remove, waker),
            "pin" => self.act(Act::Pin, waker),
            "archive" => self.act(Act::Archive, waker),
            _ => Outcome::Stay,
        };
        // Remove's question stands in its section: brought into view.
        if word == "remove" {
            let layout = self.lay_out(size, scale);
            self.jump_to("Remove", &layout);
        }
        outcome
    }
}

/// What can go of a project (or of all): how many, how much room, whether
/// there is more than was counted.
pub(super) fn cleanup_of(section: &Section, of: Option<&str>) -> (usize, u64, bool) {
    let Some(Ok(cleanup)) = &section.can_go else { return (0, 0, false) };
    let items = cleanup.items.iter().filter(|gone| !gone.why.is_empty() && of.is_none_or(|root| gone.root == root));
    items.fold((0, 0, false), |(n, bytes, more), gone| (n + 1, bytes.saturating_add(gone.bytes), more || gone.more))
}

/// Words cut with "…" where they do not fit `room`.
fn fit_words(words: &str, style: Style, room: i32, scale: f64) -> String {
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

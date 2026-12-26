//! The page Updates of Settings, as the window keeps it (ADR 0078): what it
//! knows of the Moonship and the agents of every computer, and what is done
//! as something of that is pressed. The Core of each computer brings what is
//! asked for, or does it of itself; this only tells and asks.
use super::*;
use crate::app::agents::Show;
use crate::app::new_tab::Profile;
use crate::app::setting_up::Reach;
use crate::app::updates_page::{Do, Machine, Outcome, PRESSED, Thing, UpdatesPage};
use crate::update::Version;
use crate::updates::{self, Entry, Kind, own};
use crate::versions::Told;

/// How long what was read of a version is good enough as the page opens.
const YOUNG: Duration = Duration::from_secs(10 * 60);

#[derive(Default)]
pub(super) struct UpdatesCard {
    page: Option<UpdatesPage>,
    /// Words on their way to a computer.
    telling: Vec<mpsc::Receiver<Result<(), String>>>,
}

/// The agents of a computer, each program once, whichever of its profiles run
/// it: one whose version was not read yet with the first of its agent, so
/// that no row comes and goes as they are read.
fn programs(connection: &Connection, profiles: &[Profile], entries: &[Entry]) -> Vec<Thing> {
    let mut things: Vec<Thing> = Vec::new();
    for profile in profiles {
        let (told, asking) = (connection.version(&profile.id), connection.asking_version(&profile.id));
        let same = |thing: &&mut Thing| {
            thing.agent == Some(profile.agent)
                && match (&thing.told, &told) {
                    (Some(one), Some(other)) => one.program == other.program,
                    _ => true,
                }
        };
        if let Some(thing) = things.iter_mut().find(same) {
            thing.profiles.push(profile.id.clone());
            (thing.told, thing.asking) = (thing.told.take().or(told), thing.asking || asking);
            continue;
        }
        // Another program of an agent there is one of already is called as
        // its profile is.
        let title = if things.iter().any(|thing| thing.agent == Some(profile.agent)) { &profile.title } else { profile.agent.title() };
        things.push(Thing { kind: Kind::Update, profiles: vec![profile.id.clone()], title: title.to_owned(), agent: Some(profile.agent), told, asking, entry: None, lies: None });
    }
    for thing in &mut things {
        thing.entry = entries.iter().find(|entry| entry.kind == Kind::Update && thing.profiles.iter().any(|id| entry.of(id))).cloned();
    }
    things
}

impl Viewer {
    /// Every computer as the page shows it, this one first.
    fn updates_machines(&self) -> Vec<Machine> {
        let older: HashMap<String, Version> = self.fleet.machines(&self.connection).into_iter().filter_map(|machine| Some((machine.name, machine.older?))).collect();
        // What this computer brings to another is kept here.
        let from_here: Vec<Entry> = self.heard_of("local").map(|(_, bar, _)| updates::read(bar.updates())).unwrap_or_default().into_iter().filter(|entry| !entry.on.is_empty()).collect();
        let lies = self.updater.as_ref().and_then(|updater| if let Stage::Replaced(version) = updater.stage() { Some(version.to_string()) } else { None });
        let all = self.set_up_machines().into_iter().map(|of| {
            let heard = self.heard_of(&of.name);
            let entries = heard.map(|(_, bar, _)| updates::read(bar.updates())).unwrap_or_default();
            let mut moonship = Thing {
                kind: Kind::Moonship,
                profiles: vec![own::NAME.to_owned()],
                title: "Moonship".to_owned(),
                agent: None,
                told: heard.and_then(|(connection, ..)| connection.version(own::NAME)).filter(|told| !told.installed.is_empty()),
                asking: heard.is_some_and(|(connection, ..)| connection.asking_version(own::NAME)),
                entry: entries.iter().find(|entry| entry.kind == Kind::Moonship && entry.on.is_empty()).or_else(|| from_here.iter().find(|entry| entry.on == of.name)).cloned(),
                lies: None,
            };
            // One of before it could tell of itself is brought up to date
            // from here.
            if let (None, Some(version)) = (&moonship.told, older.get(&of.name)) {
                moonship.told = Some(Told { installed: version.to_string(), newest: Version::current().to_string(), state: "behind".into(), command: format!("moonship bridge install {}", of.name), runs: true, ..Told::default() });
            }
            if let Some(version) = lies.as_ref().filter(|_| of.name == "local") {
                moonship.told = Some(Told { installed: Version::current().to_string(), ..moonship.told.unwrap_or_default() });
                moonship.lies = Some(version.clone());
            }
            let things = heard.map(|(connection, bar, _)| programs(connection, bar.projects.profiles.as_deref().unwrap_or_default(), &entries)).unwrap_or_default();
            Machine {
                things: std::iter::once(moonship).chain(things).collect(),
                itself: heard.and_then(|(_, bar, _)| bar.projects.itself),
                set_up: of.told,
                // Its rows say what is older, and offer to mend it.
                reach: if of.reach == Reach::Older { Reach::There } else { of.reach },
                name: of.name,
                title: of.title,
            }
        });
        all.collect()
    }

    /// Whether Moonship on a computer comes up to date by itself: that does
    /// it, or where it is of before it could this one does it there. Not
    /// where it was tried in vain.
    pub(super) fn moonship_comes_itself(&self, name: &str) -> bool {
        let does = |of: &str, on: &str| {
            self.heard_of(of).filter(|(_, bar, _)| bar.projects.itself.is_some_and(|itself| itself.moonship == updater::Mode::Download)).is_some_and(|(_, bar, _)| {
                !updates::read(bar.updates()).iter().any(|entry| entry.kind == Kind::Moonship && entry.on == on && entry.wants())
            })
        };
        let knows = self.heard_of(name).is_some_and(|(_, bar, _)| bar.projects.itself.is_some());
        if knows { does(name, "") } else { does("local", name) }
    }

    /// The updates that began by themselves, on any computer that answers,
    /// and are a person's now: what each is of, and what is said of it. Those
    /// of agents that ask something the bar tells with those that go on.
    pub(super) fn stuck_updates(&self) -> Option<crate::app::foot::Goes> {
        let mut all = Vec::new();
        let front = self.connection.name();
        for name in std::iter::once(front).chain(self.fleet.every_bar().map(|(name, ..)| name).filter(|name| *name != front)) {
            let Some((_, bar, true)) = self.heard_of(name) else { continue };
            for entry in updates::read(bar.updates()).into_iter().filter(|entry| entry.by_itself && entry.wants()) {
                let on = if entry.on.is_empty() { name } else { entry.on.as_str() };
                all.push((if on == "local" { entry.title.clone() } else { format!("{} on {on}", entry.title) }, entry.says()));
            }
        }
        crate::app::foot::Goes::stuck(&all)
    }

    /// Asks every computer that answers for the versions of its agents and of
    /// its Moonship: anew where a person asked for that.
    fn ask_every_version(&self, view: View, fresh: bool) {
        for of in self.set_up_machines() {
            let Some((connection, bar, true)) = self.heard_of(&of.name) else { continue };
            let ids: Vec<String> = std::iter::once(own::NAME.to_owned()).chain(bar.projects.profiles.iter().flatten().filter(|_| bar.projects.versions).map(|profile| profile.id.clone())).collect();
            if fresh {
                connection.ask_versions(&ids, &view.waker(), true);
            } else {
                connection.ask_versions_after(&ids, YOUNG, &view.waker());
            }
        }
    }

    /// The page in Settings' place for it: made as that shows, fed before
    /// each frame, and gone with it.
    pub(super) fn tend_updates_page(&mut self, view: View, place: Option<crate::app::settings_screen::Place>) {
        let Some(place) = place else {
            self.updates_card.page = None;
            return self.hear_updates(view);
        };
        self.ask_every_version(view, false);
        let machines = self.updates_machines();
        let page = self.updates_card.page.get_or_insert_with(UpdatesPage::default);
        page.inside = Some(place);
        if page.take(machines) {
            view.request_frame();
        }
        self.hear_updates(view);
    }

    /// Something came to the window, from any computer: the page is drawn
    /// anew where that is news to it. Its versions and its updates come so.
    pub(super) fn updates_woken(&mut self, view: View) {
        self.hear_updates(view);
        if self.updates_card.page.is_none() {
            return;
        }
        let machines = self.updates_machines();
        if self.updates_card.page.as_mut().is_some_and(|page| page.take(machines)) {
            view.request_frame();
        }
    }

    /// Takes in what the computers answered. What one refused is said in the
    /// window, wherever the person is by then.
    fn hear_updates(&mut self, view: View) {
        let mut refused = Vec::new();
        self.updates_card.telling.retain(|answer| match answer.try_recv() {
            Ok(answer) => {
                refused.extend(answer.err());
                false
            }
            Err(mpsc::TryRecvError::Empty) => true,
            Err(mpsc::TryRecvError::Disconnected) => false,
        });
        for why in refused {
            if let Some(page) = &mut self.updates_card.page {
                page.refused();
            }
            // Another window was faster: its computer told how it stands.
            if why != updates::GONE {
                self.toast_failed(view, why);
            }
        }
    }

    /// Says each of `all` to the Core of a computer, in turn, beside the
    /// window.
    fn tell_updates(&mut self, view: View, name: &str, all: Vec<Vec<String>>) {
        let Some((connection, ..)) = self.heard_of(name) else { return };
        let (connection, waker) = (connection.clone(), view.waker());
        let (tx, rx) = mpsc::channel();
        let sent = std::thread::Builder::new().name("updates".into()).spawn(move || {
            let _ = tx.send(all.iter().try_for_each(|words| connection.updates(words).map(drop)));
            waker.wake();
        });
        if sent.is_ok() {
            self.updates_card.telling.push(rx);
        }
    }

    /// Has a computer bring what is behind there, by the ids of what was
    /// pressed.
    fn begin_updates(&mut self, view: View, name: &str, ids: &[String]) {
        let Some(page) = &self.updates_card.page else { return };
        let Some(of) = page.machines().iter().find(|of| of.name == name).cloned() else { return };
        let mut words = vec!["start".to_owned()];
        let mut from_here = false;
        for thing in of.things.iter().filter(|thing| ids.iter().any(|id| id == thing.id())) {
            let Some(told) = &thing.told else { continue };
            // Its Moonship knows nothing of this: the window of here does it.
            if thing.kind == Kind::Moonship && self.heard_of(name).is_none_or(|(connection, ..)| connection.version(own::NAME).is_none_or(|told| told.installed.is_empty())) {
                from_here = true;
                continue;
            }
            words.push(Entry { kind: thing.kind, profile: thing.id().to_owned(), profiles: if thing.kind == Kind::Moonship { Vec::new() } else { thing.profiles.clone() }, title: thing.title.clone(), from: told.installed.clone(), to: told.newest.clone(), beside: told.beside, ..Entry::default() }.asked());
        }
        if words.len() > 1 {
            self.tell_updates(view, name, vec![words]);
        }
        if from_here {
            self.update_moonship(view, vec![name.to_owned()]);
        }
    }

    pub(super) fn updates_input(&mut self, view: View, event: &Event) -> bool {
        match event {
            Event::Command(number) if Command::numbered(*number) == Some(Command::CloseTerminal) => {
                self.close_settings(view, false);
                return true;
            }
            Event::Key(_) | Event::Mouse(_) | Event::Scroll(_) | Event::Left => {}
            _ => return false,
        }
        let Some(page) = &mut self.updates_card.page else { return false };
        let outcome = page.input(view, event, self.size, self.glyphs.scale);
        if !matches!(outcome, Outcome::Stay) {
            view.waker().wake_after(PRESSED);
        }
        self.updates_did(view, outcome);
        view.request_frame();
        true
    }

    fn updates_did(&mut self, view: View, outcome: Outcome) {
        match outcome {
            Outcome::Stay => {}
            Outcome::Close => self.close_settings(view, false),
            Outcome::Refresh => self.ask_every_version(view, true),
            Outcome::Start(which) => {
                for (name, ids) in which {
                    self.begin_updates(view, &name, &ids);
                }
            }
            Outcome::Do(Do::Restart, ..) => self.open_version(view),
            Outcome::Do(Do::Command, name, id) => {
                let Some(page) = &mut self.updates_card.page else { return };
                if let Some(command) = page.command_of(&name, &id).filter(|command| !command.is_empty())
                    && view.set_pasteboard_text(&command).is_ok()
                {
                    page.copied(&name, &id);
                }
            }
            Outcome::Do(what, name, id) => {
                let Some(entry) = self.updates_card.page.as_ref().and_then(|page| page.entry_of(&name, &id)) else { return };
                // One this computer brings to another is kept here.
                let (number, keeps) = (entry.id, if entry.on.is_empty() { name } else { "local".to_owned() });
                match what {
                    Do::Answer => self.answer_there(view, &keeps, number),
                    Do::Output => {
                        self.open_agents(view, Show::First);
                        if let Some(page) = &mut self.agents_card {
                            page.show_output(&keeps, number, &view.waker());
                        }
                    }
                    _ => self.tell_updates(view, &keeps, vec![vec![what.word().to_owned(), number.to_string()]]),
                }
            }
            Outcome::SetUp => self.ask_about_agents(view),
            Outcome::Agents(name) => {
                self.open_agents(view, Show::First);
                if let Some(page) = &mut self.agents_card
                    && let Some(tab) = page.sections.iter().position(|section| section.computer == name)
                {
                    page.choose_tab(tab);
                }
            }
            Outcome::Itself(name, on) => {
                let how = if on { "install" } else { "check" };
                self.tell_updates(view, &name, ["moonship", "agents"].map(|what| ["by-itself", what, how].map(str::to_owned).to_vec()).to_vec());
            }
        }
    }

    pub(super) fn updates_turn(&self) -> bool {
        self.updates_card.page.as_ref().is_some_and(UpdatesPage::turns)
    }

    pub(super) fn draw_updates_page(&self, over: &mut Vec<Mark<'_>>) {
        if let Some(page) = &self.updates_card.page {
            page.step.set(self.turned_step());
            page.draw(self.size, self.glyphs.scale, &self.theme, over);
        }
    }

    pub(super) fn describe_updates_page(&self) -> String {
        self.updates_card.page.as_ref().map(|page| page.describe(self.size, self.glyphs.scale)).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_several_profiles_run_is_one_row_also_before_its_version_was_read() {
        let connection = Connection::default();
        let profile = |id: &str, title: &str| format!(r#"{{"id":"{id}","agent":"{}","title":"{title}","name":""}}"#, id.split('@').next().unwrap());
        let body = format!(r#"{{"profiles":[{}]}}"#, [profile("claude", "Claude Code"), profile("claude@work", "Work"), profile("claude@next", "Next"), profile("codex", "Codex")].join(","));
        let profiles = crate::app::new_tab::profiles(&crate::json::parse(&body).unwrap()).unwrap();
        let rows = |entries: &[Entry]| programs(&connection, &profiles, entries).into_iter().map(|thing| (thing.title.clone(), thing.profiles.join(" "), thing.entry.map(|entry| entry.id))).collect::<Vec<_>>();
        assert_eq!(rows(&[]), [("Claude Code".into(), "claude claude@work claude@next".into(), None), ("Codex".into(), "codex".into(), None)]);
        let told = |program: &str| Some(Told { program: program.into(), installed: "2.1.3".into(), ..Told::default() });
        connection.keep("claude", None, told("/bin/claude"));
        connection.keep("claude@work", None, told("/bin/claude"));
        connection.keep("claude@next", None, told("/next/claude"));
        let entry = Entry { id: 4, profile: "claude@work".into(), ..Entry::default() };
        assert_eq!(rows(&[entry]), [("Claude Code".into(), "claude claude@work".into(), Some(4)), ("Next".into(), "claude@next".into(), None), ("Codex".into(), "codex".into(), None)]);
    }
}

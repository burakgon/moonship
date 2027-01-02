//! The page new work starts on among all computers of the window: what each
//! told of its places and its GitHub, asked before anybody looks for
//! anything; what its button makes, brings or adds where nobody starts in it
//! yet; and what one goes to from it that is the window's, a folder that is
//! chosen, a connection, a sign-in.
use super::{
    menu::{Menu, Offer},
    *,
};
use crate::app::{
    computers::Choice,
    folders::Folders,
    new_work::{
        Do, On,
        begin::{self, Begun, What},
        coming_key, find,
        told::{Places, Progress, Repositories},
        world::{self as worlds, Heard, World},
    },
    new_workspace::{NewWorkspace, Outcome, Part},
    projects::{self, Stage},
    sidebar::Shared,
    talk::filed::{self, Look},
};
use std::cell::OnceCell;
use std::collections::HashSet;

/// So long what a computer told of its places holds for the next page, and
/// what it told of its GitHub, which is asked over the internet.
const PLACES: Duration = Duration::from_secs(20);
const REPOSITORIES: Duration = Duration::from_secs(5 * 60);

/// How many lines of what a server said are shown.
const DETAILS: usize = 8;

/// What the page knows of each computer beside its list, while the window is
/// open.
#[derive(Default)]
pub(super) struct Known {
    heard: HashMap<String, Heard>,
    /// The way each was asked over last, and when.
    asked: HashMap<(String, &'static str), (Connection, Instant)>,
    asking: Vec<(String, mpsc::Receiver<Told>)>,
    /// Those that told no places when they were asked last.
    silent: HashSet<String>,
    /// In place of the list of a computer that told none.
    blank: OnceCell<Bar>,
}

enum Told {
    Places(Option<Places>),
    Repositories(Option<Repositories>),
}

/// The computers of the window as the page sees them. In a window that holds
/// one project there is that computer alone.
pub(super) fn world<'a>(front: &'a Connection, bar: Option<&'a Bar>, fleet: &'a super::computers::Fleet, known: &'a Known) -> World<'a> {
    let blank = known.blank.get_or_init(|| Bar::new(Shared::default()));
    let bar = bar.unwrap_or(blank);
    let all = fleet.reached(front, bar);
    let computer = |(name, way, link): super::computers::Reached<'a>| worlds::Computer {
        name,
        called: bar.computer_called(name),
        link,
        route: way.map_or_else(|| Connection::unreached(name), |(route, _)| route.clone()),
        bar: way.map(|(_, bar)| bar).or_else(|| fleet.told_last(name)).unwrap_or(blank),
        heard: known.heard.get(name),
    };
    World(all.into_iter().filter(|(name, ..)| bar.whole() || *name == front.name()).map(computer).collect())
}

/// What was pressed without a word to start with, until its computer answers.
pub(super) struct Making {
    /// The draft on the page it was pressed on.
    draft: Option<u64>,
    connection: Connection,
    key: String,
    order: String,
    what: What,
    answer: mpsc::Receiver<Result<Begun, String>>,
}

/// A file that stayed behind, on its way to the chat of a Terminal: by its
/// path, and what comes of it, or why it does not.
pub(super) type Brought = (Connection, u32, String, mpsc::Receiver<Result<String, String>>);

/// What a folder is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum For {
    /// New work goes into it: the button adds it.
    Work,
    /// What is made goes into it.
    Making,
    /// Work without a project is in it.
    Loose,
    /// It is named in the words of New Work, or in the message of the chat in
    /// this Terminal; and that chat goes on in it, whose own folder is gone.
    Named(Option<u32>),
    Goes(u32),
}

impl Viewer {
    pub(super) fn world(&self) -> World<'_> {
        world(&self.connection, self.bar.as_ref(), &self.fleet, &self.starting.known)
    }

    /// Asks each computer that is there for its places, and after them for
    /// the repositories of its GitHub: `anew` as a page opens, else only
    /// those that came since.
    pub(super) fn ask_places(&mut self, view: View, anew: bool) {
        let there: Vec<_> = self.world().0.iter().filter(|there| there.link == worlds::Link::There && !there.older()).map(|there| (there.name.to_owned(), there.route.clone())).collect();
        for (name, route) in there {
            self.starting.known.ask(view, &name, &route, "places", if anew { PLACES } else { Duration::MAX });
        }
    }

    /// Takes what the computers told. Whether any did.
    pub(super) fn tend_places(&mut self, view: View) -> bool {
        let mut came = Vec::new();
        self.starting.known.asking.retain(|(name, answer)| match answer.try_recv() {
            Err(mpsc::TryRecvError::Empty) => true,
            Err(mpsc::TryRecvError::Disconnected) => false,
            Ok(told) => {
                came.push((name.clone(), told));
                false
            }
        });
        let changed = !came.is_empty();
        for (name, told) in came {
            let heard = self.starting.known.heard.entry(name.clone()).or_default();
            match told {
                Told::Places(Some(places)) => {
                    // With another account there, or none, those of the last
                    // are nobody's.
                    let account = places.github.clone().filter(|login| !login.is_empty());
                    let same = heard.repositories.as_ref().is_some_and(|known| Some(&known.login) == account.as_ref());
                    if !same {
                        heard.repositories = None;
                    }
                    heard.places = Some(places);
                    if account.is_some()
                        && let Some(route) = self.route_of(&name)
                    {
                        self.starting.known.ask(view, &name, &route, "repositories", if same { REPOSITORIES } else { Duration::ZERO });
                    }
                }
                Told::Repositories(Some(repositories)) => heard.repositories = Some(repositories),
                Told::Places(None) => drop(self.starting.known.silent.insert(name)),
                Told::Repositories(None) => {}
            }
        }
        changed
    }
}

/// A window test holds the places back for as long as this file is there, as a
/// slow connection does. With `none` in it none are told.
#[cfg(debug_assertions)]
fn held_back() -> bool {
    let Some(gate) = std::env::var_os("MOONSHIP_TEST_PLACES_GATE") else { return false };
    while let Ok(says) = std::fs::read(&gate) {
        if says == b"none" {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

impl Known {
    /// Asks a computer once more that told no places.
    pub(super) fn ask_again(&mut self, view: View, name: &str, route: &Connection) {
        if self.silent.contains(name) {
            self.ask(view, name, route, "places", Duration::ZERO);
        }
    }

    pub(super) fn is_silent(&self, name: &str) -> bool {
        self.silent.contains(name)
    }

    /// Asks a computer for one of the two, unless it was over this way and
    /// not longer ago than `holds`.
    fn ask(&mut self, view: View, name: &str, route: &Connection, what: &'static str, holds: Duration) {
        let of = (name.to_owned(), what);
        if self.asked.get(&of).is_some_and(|(way, since)| way.same(route) && since.elapsed() < holds) {
            return;
        }
        let (tx, answer) = mpsc::channel();
        let (way, waker) = (route.clone(), view.waker());
        let asking = std::thread::Builder::new().name("ask-places".into()).spawn(move || {
            let told = match what {
                #[cfg(debug_assertions)]
                "places" if held_back() => Told::Places(None),
                "places" => Told::Places(projects::request(&way, &["places"]).ok().and_then(|body| Places::read(&body))),
                _ => Told::Repositories(projects::request(&way, &["repositories", "--all"]).ok().and_then(|body| Repositories::read(&body))),
            };
            if tx.send(told).is_ok() {
                waker.wake();
            }
        });
        if asking.is_ok() {
            if what == "places" {
                self.silent.remove(name);
            }
            self.asked.insert(of, (route.clone(), Instant::now()));
            self.asking.push((name.to_owned(), answer));
        }
    }
}

impl Viewer {
    /// Makes, brings or adds what the page stands on, with nobody to start in
    /// it: the page stays, and stands on that once it is there.
    pub(super) fn make_from_page(&mut self, view: View) {
        let world = world(&self.connection, self.bar.as_ref(), &self.fleet, &self.starting.known);
        let Some(card) = &mut self.starting.card else { return };
        let Some((what, order)) = card.makes(&world) else { return };
        let (connection, draft) = (card.connection.clone(), self.starting.drafts.on_page().map(|(_, id)| id));
        let (text, key) = (order.text(), card.key_for(&order.text()));
        let (tx, answer) = mpsc::channel();
        let (route, waker, said) = (connection.clone(), view.waker(), key.clone());
        let asking = std::thread::Builder::new().name("new-project".into()).spawn(move || {
            if tx.send(begin::ask(&route, &said, &order)).is_ok() {
                waker.wake();
            }
        });
        if asking.is_err() {
            card.refused("This computer has no room for another task right now.".into());
        } else {
            card.begin(what.underway());
            self.starting.making.push(Making { draft, connection, key, order: text, what, answer });
        }
        view.request_frame();
    }

    /// Takes what became of that. A page that was left for something else
    /// meanwhile is not that one's any more: the list has it.
    pub(super) fn tend_making(&mut self, view: View) {
        let mut ended = Vec::new();
        self.starting.making.retain_mut(|one| match one.answer.try_recv() {
            Err(mpsc::TryRecvError::Empty) => true,
            Err(mpsc::TryRecvError::Disconnected) => {
                ended.push((one.draft, one.connection.clone(), one.key.clone(), one.order.clone(), one.what.clone(), Err("It stopped halfway. Try again.".to_owned())));
                false
            }
            Ok(answer) => {
                ended.push((one.draft, one.connection.clone(), one.key.clone(), one.order.clone(), one.what.clone(), answer));
                false
            }
        });
        for (draft, connection, key, order, what, answer) in ended {
            if let Some(bar) = self.bar_of(&connection) {
                bar.projects.refresh();
            }
            let there = draft.is_some() && self.starting.drafts.on_page().map(|(_, id)| id) == draft;
            match (self.starting.card.as_mut().filter(|_| there), answer) {
                (Some(card), Ok(begun)) => {
                    card.began(&begun, &what);
                    self.starting.keep();
                }
                (Some(card), Err(why)) => card.fell(order, &key, why),
                (None, Ok(_)) => {}
                (None, Err(why)) => self.opening_failed(view, &why),
            }
            view.waker().wake();
            view.request_frame();
        }
    }

    /// The window goes where its page is: what lies behind that is of the
    /// computer the work starts on, as soon as that is there. Esc goes back
    /// to the one that was in front before.
    pub(super) fn go_with_page(&mut self, view: View) {
        let Some(card) = &self.starting.card else { return };
        let to = card.connection.name().to_owned();
        if to == self.connection.name() || card.connection.leads_nowhere() || !self.main() || self.machine_blocked() || self.starting.choosing() {
            return;
        }
        if !self.world().find(&to).is_some_and(|there| there.link == worlds::Link::There) {
            return;
        }
        let from = self.starting.back.take().unwrap_or_else(|| self.connection.name().to_owned());
        let auto = std::mem::take(&mut self.starting.auto);
        let card = self.starting.card.take();
        self.lift_page(view);
        self.go_to(view, &to);
        self.starting.card = card;
        self.starting.auto = auto;
        self.starting.back = Some(from).filter(|from| from != self.connection.name());
        self.lay_page(view, false);
        view.request_frame();
    }

    /// What the page, its list or one of its menus leads to.
    pub(super) fn page_does(&mut self, view: View, what: Do) {
        let Some(room) = self.page_room() else { return };
        let world = world(&self.connection, self.bar.as_ref(), &self.fleet, &self.starting.known);
        let Some(card) = &mut self.starting.card else { return };
        let before = card.source.as_ref().map(|source| source.root.clone());
        let outcome = card.does(&world, room, what);
        card.go_on_from(view, &world);
        let after = card.source.as_ref().map(|source| source.root.clone());
        self.starting.keep();
        self.new_work_outcome(view, outcome);
        self.go_with_page(view);
        if after.is_some() && after != before {
            self.hand_page(view, None);
        }
        view.request_frame();
    }

    /// The menus of the page: its computer, with what choosing each means;
    /// the folders work without a project can be in; and what the server
    /// said where something failed.
    fn card_menu(&mut self, view: View, part: Part, under: Rect) {
        let mut menu = Menu::new();
        let world = self.world();
        let Some(card) = &self.starting.card else { return };
        match part {
            Part::Computer => {
                for place in find::places(&card.aim, &world) {
                    if place.several.is_empty() {
                        menu.choose(place.called, place.tick, Offer::Work(place.does));
                    } else {
                        let mut sub = Menu::new();
                        for (words, what) in place.several {
                            sub.add(words, Offer::Work(what));
                        }
                        menu.sub(place.called, sub);
                    }
                    if !place.says.is_empty() {
                        menu.line(&place.says);
                    }
                    if place.off {
                        menu.off();
                    }
                }
                menu.rule();
                menu.add("Add a Computer…", Offer::Work(Do::AddComputer));
            }
            Part::Project => self.own_folders(&mut menu),
            Part::Plus => {
                menu.add("Add Pictures or Files…", Offer::Work(Do::Files));
                menu.add(card.names_folders(), Offer::Work(Do::NameFolder));
            }
            Part::Another => {
                for row in find::general(&card.aim, &world) {
                    menu.choose(row.name, row.tick, Offer::Work(row.does));
                }
                menu.rule();
                menu.add("Choose Folder…", Offer::Work(Do::AnotherFolder));
            }
            _ => {
                let Some(said) = card.details(&world) else { return };
                for line in said.lines().map(str::trim).filter(|line| !line.is_empty()).take(DETAILS) {
                    menu.add(line, Offer::Off);
                    menu.off();
                }
                menu.rule();
                menu.add("Copy", Offer::Copy(said));
            }
        }
        self.offer_at(view, menu, Some(under));
    }

    /// The part of it that is the window's.
    pub(super) fn page_goes(&mut self, view: View, what: Do) {
        let Some(card) = &self.starting.card else { return };
        let (at, on) = (card.aim.at.clone(), card.aim.on.clone());
        match what {
            Do::Connect if self.main() => self.connect(view, at, None),
            Do::Connect => self.have_main(view, false, move |main, main_view| main.connect(main_view, at, Some(view))),
            Do::Update => {
                self.open_computers(view, Some(&at));
                self.computer_choice(view, at, Choice::Install);
            }
            Do::AddComputer => self.open_add_computer(view),
            Do::AgentSignIn => self.sign_in_from_page(view),
            Do::OpenFolder(computer) => self.ask_folder(view, &computer, For::Work),
            Do::ItIsThere => self.ask_folder(view, &at, For::Work),
            Do::AnotherPlace => self.ask_folder(view, &at, For::Making),
            Do::AnotherFolder => self.ask_folder(view, &at, For::Loose),
            Do::NameFolder => self.ask_folder(view, &at, For::Named(None)),
            // Its page knows where it may have gone, and joins it again.
            Do::Find => {
                if let On::Project(root) = on {
                    self.open_project_tab(view, root, at, "new-work");
                }
            }
            Do::Publish => {
                if let On::Lost(lost) = on {
                    self.open_project_tab(view, lost.root, lost.computer, "new-work");
                    self.project_more(view, "publish");
                }
            }
            Do::GoTo(id) => self.open_on_its_way(view, &at, &id),
            Do::Stop => {
                if let On::Arriving(id) = on {
                    self.stop_coming(view, &at, &id);
                }
            }
            Do::SignIn => self.run_from_page(view, &at, "gh auth login --hostname github.com"),
            Do::InstallGit => {
                let line = self.world().find(&at).and_then(|there| there.places()).map(|places| places.install.clone()).unwrap_or_default();
                if !line.is_empty() {
                    self.run_from_page(view, &at, &line);
                }
            }
            _ => {}
        }
        view.request_frame();
    }

    /// Runs a line in a Terminal of the home folder of a computer, for a
    /// person to go on with: what is written on the page is there again
    /// after.
    fn run_from_page(&mut self, view: View, computer: &str, line: &str) {
        let Some(home) = self.world().find(computer).and_then(|there| there.home()) else { return };
        if computer != self.connection.name() {
            return;
        }
        self.put_card_away(view);
        let (mut argv, _, env) = self.connection.shell(&self.settings);
        argv.extend(["-c".to_owned(), format!("{line}; exec \"${{SHELL:-/bin/sh}}\" -l")]);
        self.start_terminal(view, Request::Open { argv, cwd: home, env }, None);
        // Signed in or installed there, the next page asks anew.
        self.starting.known.asked.retain(|(name, _), _| name != computer);
    }

    /// Asks for a folder of a computer: this one's own in the system's
    /// window, that of another in the list of its folders.
    pub(super) fn ask_folder(&mut self, view: View, computer: &str, what: For) {
        self.no_repository();
        let Some(route) = self.route_of(computer) else { return };
        self.starting.wanted = Some((computer.to_owned(), what));
        if route.remote() || self.control {
            let any = matches!(what, For::Named(_) | For::Goes(_));
            self.starting.folders = Some(if any { Folders::of_any(view, route) } else { Folders::open(view, route) });
        } else {
            let (title, button) = match what {
                For::Work => ("Choose the folder of a project", "Open"),
                For::Making => ("Choose the folder it goes into", "Choose"),
                For::Loose => ("Choose a folder to work in", "Choose"),
                For::Named(_) => ("Choose a folder to name in the message", "Add"),
                For::Goes(_) => ("Choose the folder the chat goes on in", "Choose"),
            };
            if let Err(reason) = view.choose_folder(title, button) {
                self.tell_failure(view, &format!("Cannot ask for a folder: {reason}"));
            }
        }
        view.request_frame();
    }

    /// A folder of a computer was chosen for new work: the page stands on it,
    /// and its button adds it. One that is a project here already is that.
    pub(super) fn work_in_folder(&mut self, view: View, computer: &str, folder: &str) {
        let spot = self.world().find(computer).and_then(|there| there.taken(folder));
        let home = self.world().find(computer).and_then(|there| there.home());
        // One's home is no project: work in it is work without one.
        if home.as_deref() == Some(folder.trim_end_matches('/')) {
            if self.starting.turns() {
                return self.toast_failed(view, "The home folder is no project. Choose a folder in it.");
            }
            return self.new_work_without_project(view, computer, Some(folder));
        }
        let to = match spot {
            Some(worlds::Spot::Project(root)) => Do::Project(computer.to_owned(), root),
            _ => Do::Folder(computer.to_owned(), folder.trim_end_matches('/').to_owned()),
        };
        if self.starting.writing() {
            return self.page_does(view, to);
        }
        // Whatever it was chosen from makes room for the page.
        self.clear_front(view);
        self.leave_pages(view);
        let mut aim = self.starting.aim_on(self.connection.name());
        match &to {
            Do::Project(computer, root) => aim.project(computer, root),
            _ => aim.folder(computer, folder.trim_end_matches('/')),
        }
        self.compose_for_aim(view, aim);
    }
}

/// The chat of a clone that is in front, or was as it closed by itself.
pub(super) struct Watched {
    computer: String,
    id: String,
    terminal: u32,
    /// Since when its Terminal is not there any more.
    gone: Option<Instant>,
}

/// So long after its chat closed a clone may tell that it came to nothing,
/// for the page to come back by itself.
const FALLEN: Duration = Duration::from_secs(5);

/// What is said of a clone that came to nothing, with everything that was
/// written for it: until its computer told that.
pub(super) struct Returning {
    computer: String,
    connection: Connection,
    id: String,
    answer: mpsc::Receiver<Result<Progress, String>>,
}

impl Viewer {
    /// A press on what is on its way to a computer: the chat that waits for
    /// it, the page on it where nobody does yet; and for one that came to
    /// nothing the page it was begun on, with all that was written since.
    pub(super) fn open_on_its_way(&mut self, view: View, computer: &str, id: &str) {
        let Some((stage, terminal)) = self.list_named(computer).and_then(|bar| bar.projects.offers.arrives(id)).map(|one| (one.stage, one.terminal)) else { return };
        match (stage, terminal) {
            (Stage::Failed, _) => self.take_back(view, computer, id),
            (_, Some(terminal)) => {
                self.page_gives_way(view);
                self.show_on(view, computer, terminal);
            }
            (_, None) => {
                let mut aim = self.starting.aim_on(self.connection.name());
                aim.arriving(computer, id);
                self.compose_for_aim(view, aim);
            }
        }
    }

    /// A clone that comes to nothing while its chat is in front gives the
    /// page back by itself. One that was left for something else waits in the
    /// list, and nobody is taken away from what they are at.
    pub(super) fn tend_fallen(&mut self, view: View) {
        let Some(bar) = &self.bar else { return };
        let (computer, front) = (self.connection.name(), bar.focus());
        let shown = bar.projects.offers.arriving.iter().find_map(|one| Some((one, one.terminal.filter(|terminal| Some(*terminal) == front)?)));
        if let Some((one, terminal)) = shown {
            self.starting.watched = Some(Watched { computer: computer.to_owned(), id: one.id.clone(), terminal, gone: None });
        }
        let Some(watched) = self.starting.watched.as_mut().filter(|watched| watched.computer == computer) else { return };
        let there = bar.ids().contains(&watched.terminal);
        let fell = match bar.projects.offers.arrives(&watched.id) {
            Some(one) if one.stage == Stage::Failed => true,
            Some(_) if there => {
                if front != Some(watched.terminal) {
                    self.starting.watched = None;
                }
                return;
            }
            Some(_) => {
                if watched.gone.get_or_insert_with(Instant::now).elapsed() > FALLEN {
                    self.starting.watched = None;
                }
                return;
            }
            // It is a project by now.
            None => false,
        };
        let watched = self.starting.watched.take();
        // Its Terminal may have been the last: the page that came for want of
        // anything else is nothing one went on to, but for what is on it.
        let empty = self.starting.card.as_ref().is_some_and(|card| card.draft().nothing());
        let free = !self.starting.in_front() || self.starting.gives_way() && empty;
        if let Some(watched) = watched.filter(|_| fell && free) {
            self.take_back(view, &watched.computer, &watched.id);
        }
    }

    /// Asks a computer for all that was written for what came to nothing
    /// there: the page comes back with it.
    pub(super) fn take_back(&mut self, view: View, computer: &str, id: &str) {
        if self.starting.returning.iter().any(|one| one.id == id && one.computer == computer) {
            return;
        }
        let Some(connection) = self.route_of(computer) else { return };
        let (tx, answer) = mpsc::channel();
        let (route, waker, of) = (connection.clone(), view.waker(), id.to_owned());
        let asking = std::thread::Builder::new().name("take-back".into()).spawn(move || {
            let told = projects::request(&route, &["coming", &of]).and_then(|body| Progress::read(&body).ok_or_else(|| "The computer's answer could not be read.".to_owned()));
            if tx.send(told).is_ok() {
                waker.wake();
            }
        });
        if asking.is_ok() {
            self.starting.returning.push(Returning { computer: computer.to_owned(), connection, id: id.to_owned(), answer });
        }
    }

    pub(super) fn tend_taken_back(&mut self, view: View) {
        let mut came = Vec::new();
        self.starting.returning.retain(|one| match one.answer.try_recv() {
            Err(mpsc::TryRecvError::Empty) => true,
            Err(mpsc::TryRecvError::Disconnected) => false,
            Ok(told) => {
                came.push((one.computer.clone(), one.connection.clone(), one.id.clone(), told));
                false
            }
        });
        for (computer, connection, id, told) in came {
            match told.map(|progress| self.page_comes_back(view, &computer, &id, progress)) {
                Ok(true) => self.forget_coming(connection, id),
                Ok(false) => {}
                // It stays in the list, with all that was written.
                Err(why) => self.toast_failed(view, why),
            }
        }
    }

    /// The page an order was given on, with everything that was written for
    /// it since, in order, also what stood unsent in the field of its chat,
    /// and why it came to nothing. Whether it is there.
    fn page_comes_back(&mut self, view: View, computer: &str, id: &str, mut progress: Progress) -> bool {
        let Some(ordered) = begin::Ordered::read(&progress.order) else { return false };
        let there = self.starting.writing();
        let front = self.starting.card.as_ref().filter(|card| card.turns().is_none() && !card.draft().nothing()).map(|card| card.aim.kept_by());
        self.starting.set_down();
        let mut aim = self.starting.aim_on(self.connection.name());
        ordered.onto(&mut aim, computer, &progress);
        let (at, key) = aim.kept_by();
        let (mut written, unsent) = crate::app::talk::all_written(&progress.chat, &progress.said, &progress.draft);
        // And what was written on its page while it was on its way.
        self.starting.drafts.becomes(&[(computer.to_owned(), coming_key(id))], &(at.clone(), key.clone()));
        // What is on the page for this very one goes on behind it.
        let own = if front.is_some_and(|of| of == (at.clone(), key.clone())) { self.starting.drafts.open(&at, &key) } else { Default::default() };
        written.extend(Some(own.words.trim().to_owned()).filter(|words| !words.is_empty()));
        let words = written.join("\n\n");
        let sent = self.starting.sent.iter().find(|(key, _)| *key == progress.key).map(|(_, files)| files.clone()).unwrap_or_default();
        // Its files lie here, or came to its computer already.
        progress.attached.extend(unsent.iter().filter_map(|file| Some((file.str("name").unwrap_or_default().to_owned(), file.str("path")?.to_owned()))));
        let (mut files, gone) = ordered.files_back(self.route_of(computer).is_some_and(|route| !route.remote()), &progress, &sent);
        for path in unsent.iter().filter_map(|file| file.str("local")).chain(own.files.iter().map(String::as_str)) {
            if !files.iter().any(|file| file == path) {
                files.push(path.to_owned());
            }
        }
        // Where nothing was sent along with it that is what there is.
        let draft = if words.is_empty() && files.is_empty() {
            self.starting.drafts.open(&at, &key)
        } else {
            self.starting.drafts.again(&at, &key, &words);
            crate::app::new_workspace::Draft { words, files, ..Default::default() }
        };
        let world = world(&self.connection, self.bar.as_ref(), &self.fleet, &self.starting.known);
        let mut card = NewWorkspace::open(view, &world, aim, None, false, draft).with_form(self.settings.chat);
        card.began_with(&ordered);
        (self.starting.card, self.starting.auto) = (Some(card), false);
        self.starting.keep();
        crate::app::talk::forget_field(&progress.chat);
        self.lay_page(view, there);
        if !gone.is_empty() {
            self.toast_failed(view, format!("{} did not come back with it. Attach {} again.", crate::app::page::names(&gone), if gone.len() == 1 { "it" } else { "them" }));
        }
        view.request_frame();
        true
    }

    /// Stops what is on its way to a computer.
    pub(super) fn stop_coming(&mut self, view: View, computer: &str, id: &str) {
        let Some(route) = self.route_of(computer) else { return };
        let (waker, id) = (view.waker(), id.to_owned());
        let _ = std::thread::Builder::new().name("stop-clone".into()).spawn(move || {
            let _ = projects::request(&route, &["coming-stop", &id]);
            waker.wake();
        });
    }

    /// Its computer can forget what is on the page again.
    pub(super) fn forget_coming(&mut self, route: Connection, id: String) {
        let _ = std::thread::Builder::new().name("forget-clone".into()).spawn(move || {
            let _ = projects::request(&route, &["coming-done", &id]);
        });
    }

    /// The computers that can be asked now, each as an order names it: this
    /// one by the name its answers are signed with.
    pub(super) fn near(&self) -> Vec<(String, String)> {
        let there = |computer: &&worlds::Computer<'_>| computer.link == worlds::Link::There && !computer.older();
        self.world().0.iter().filter(there).map(|computer| (begin::named(computer.name), computer.called.clone())).collect()
    }

    /// Fetches a file that stayed behind in the project `root` on the
    /// computer an order names `from`, for the chat of a Terminal here.
    pub(super) fn bring_file(&mut self, view: View, terminal: u32, from: &str, root: String, path: String) {
        let named = self.world().0.iter().find(|computer| begin::named(computer.name) == from).map(|computer| computer.name.to_owned());
        let route = named.and_then(|name| self.route_of(&name));
        let (tx, answer) = mpsc::channel();
        let (waker, of, gone) = (view.waker(), path.clone(), format!("{from} is not connected."));
        let asked = std::thread::Builder::new().name("bring-file".into()).spawn(move || {
            let came = route.ok_or(gone).and_then(|route| projects::request(&route, &["left-file", &root, &of]));
            let came = came.and_then(|body| crate::chat::js::J::parse(&body).as_ref().and_then(|told| told.str("data")).map(str::to_owned).ok_or_else(|| crate::projects::CHECK.to_owned()));
            if tx.send(came).is_ok() {
                waker.wake();
            }
        });
        if asked.is_ok() {
            self.starting.brought.push((self.connection.clone(), terminal, path, answer));
        }
    }

    pub(super) fn tend_brought(&mut self) {
        let talks = &mut self.talks;
        self.starting.brought.retain(|(route, terminal, path, answer)| {
            let came = match answer.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return true,
                Err(mpsc::TryRecvError::Disconnected) => Err(crate::projects::CHECK.to_owned()),
                Ok(came) => came,
            };
            talks.brought(route, *terminal, path, came);
            false
        });
    }

    /// Takes what a press on the page, or one of its keys, comes to.
    pub(super) fn new_work_outcome(&mut self, view: View, outcome: Outcome) {
        let Some(card) = &self.starting.card else { return };
        let route = card.connection.clone();
        match outcome {
            Outcome::Stay => {}
            Outcome::Close => self.back_from_page(view),
            Outcome::Do(what) => self.page_goes(view, what),
            Outcome::Form(chat) => self.new_work_form(view, chat),
            Outcome::Menu(part @ (Part::Agent | Part::Other(_)), rect) => self.pick_agent(view, part, rect),
            Outcome::Menu(Part::AddRepository, rect) => {
                if let Some(root) = card.source.as_ref().map(|source| source.root.clone()) {
                    self.offer_repositories(view, route.name(), &root, rect);
                }
            }
            Outcome::Menu(part, rect) => self.card_menu(view, part, rect),
            Outcome::Start => self.start_card(view, false),
            Outcome::StartBehind => self.start_card(view, true),
            // The project's page in Settings, where its setup is changed;
            // the page stays behind it (0.31).
            Outcome::Settings => {
                if let Some(root) = card.source.as_ref().map(|source| source.root.clone()) {
                    self.open_project_tab(view, root, route.name().to_owned(), "setup");
                }
            }
            // "Make This the Default for orbit": its computer keeps where
            // the project's work goes from now.
            Outcome::Always(folder) => {
                if let Some(root) = card.source.as_ref().map(|source| source.root.clone()) {
                    let place = match folder {
                        Some(true) => "folder",
                        Some(false) => "branch",
                        None => "none",
                    };
                    self.set_always_place(view, &route, &root, place);
                }
            }
            Outcome::Files => {
                self.starting.asked_files = self.starting.drafts.on_page();
                let folders = self.starting.card.as_ref().is_some_and(|card| card.takes_folders());
                let asks = if folders { "Choose pictures and files to send, or folders to name in the words" } else { "Choose pictures or files to send" };
                if let Err(reason) = view.choose_files(asks, "Add", folders) {
                    self.starting.asked_files = None;
                    eprintln!("moonship: {reason}");
                }
            }
            Outcome::Look(path) => match filed::look(&path) {
                Ok(Look::Document) => self.read_kept(&path),
                Ok(Look::Text) => self.read_as_text(&path),
                Ok(Look::Names) => match filed::names_in(&path) {
                    Some(list) => self.read_as_text(&list),
                    None => self.show_file(&path),
                },
                Ok(Look::InFolder) => self.show_file(&path),
                Err(why) => self.toast_failed(view, &why),
            },
            Outcome::Resume(conversation) => {
                self.put_card_away(view);
                self.resume_conversation(view, route, conversation, None);
            }
            Outcome::Conversations => self.handle(view, Event::Command(Command::ResumeConversation as isize)),
        }
    }
}

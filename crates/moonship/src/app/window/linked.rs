//! What comes to the page of new work from elsewhere (0.54): a link of
//! Moonship's own that fills it in, and a message of a chat that is quoted on
//! it. Nothing is started by either, and words that are there are not lost:
//! a link asks first, and a message goes under them.
use super::confirm::Matter;
use super::menu::{Menu, Offer};
use super::*;
use crate::app::new_workspace::linked::{self, Linked};
use crate::app::question::{Question, Tone, Words};
use crate::app::talk::Quote;
use crate::app::talk::under::Of;

/// How long it waits for its page, as while the projects are being read.
const WAITS: Duration = Duration::from_secs(60);

/// The link the application was started with, where it is started for one.
static AT_START: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub fn at_start(link: &str) {
    *AT_START.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(link.to_owned());
}

pub(super) fn of_start() -> Option<String> {
    AT_START.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take()
}

/// What the page that is asked for is to have on it.
#[derive(Clone, Debug)]
pub(super) enum Bringing {
    /// With the project it names, where there is none of that name.
    Link(Linked, Option<String>),
    /// Words to stand under what is there.
    Under(String),
}

impl Viewer {
    /// The link that waited for the projects, once they are there.
    pub(super) fn follow_ours(&mut self, view: View) {
        if self.main()
            && self.bar.as_ref().is_some_and(|bar| bar.projects.ready || bar.projects.error.is_some())
            && let Some(address) = of_start()
        {
            self.open_ours(view, &address);
        }
    }

    /// One of Moonship's own links, from another application, an answer or a
    /// page.
    pub(super) fn open_ours(&mut self, view: View, address: &str) {
        if !self.main() {
            let address = address.to_owned();
            return self.have_main(view, true, move |main, view| main.open_ours(view, &address));
        }
        // It waits until it is known which projects there are.
        if self.bar.as_ref().is_some_and(|bar| !bar.projects.ready && bar.projects.error.is_none()) && !self.connection.disconnected() {
            return at_start(address);
        }
        let link = match linked::read(address) {
            Ok(link) => link,
            Err(why) => return self.toast_failed(view, why),
        };
        // The first of that name: on the computer in front, on this one, then
        // on any other.
        let front = self.connection.name().to_owned();
        let found = link.project.as_deref().map(|name| {
            let world = self.world();
            let mut all: Vec<_> = world.0.iter().collect();
            all.sort_by_key(|computer| (computer.name != "local", computer.name != front));
            all.iter().find_map(|computer| {
                let project = computer.projects().find(|ws| computer.name_of(&ws.root).is_some_and(|called| called.eq_ignore_ascii_case(name)))?;
                Some((computer.name.to_owned(), project.root.clone()))
            })
        });
        let unknown = link.project.clone().filter(|_| matches!(found, Some(None)));
        self.starting.brings = Some((Instant::now(), Bringing::Link(link, unknown)));
        match found.flatten() {
            Some((computer, root)) => {
                let mut aim = self.starting.aim_on(&front);
                aim.project(&computer, &root);
                self.compose_for_aim(view, aim);
            }
            // The page that is open already is that of the project it has.
            None if self.starting.writing() && !self.starting.turns() => {
                self.write_on(view);
                self.bring_to_page(view);
            }
            None => self.new_selected_workspace(view),
        }
    }

    /// Puts what was asked for on the page that is there now: words that
    /// stand on it already are asked about before a link takes their place.
    pub(super) fn bring_to_page(&mut self, view: View) {
        // One whose page did not come in good time is not another page's.
        let Some((_, brings)) = self.starting.brings.take().filter(|(since, _)| since.elapsed() < WAITS) else { return };
        let Some(card) = self.starting.card.as_ref().filter(|card| card.turns().is_none()) else { return };
        let draft = card.draft();
        if matches!(brings, Bringing::Link(..)) && !draft.words.trim().is_empty() {
            let words = Words { card: "link question", cancel: "keep", accept: "replace" };
            let line = "A link fills in new work, and there are words on the page already. They are gone once the link’s take their place.".to_owned();
            let mut question = Question::new(words, "Replace What You Wrote?".to_owned(), vec![(Tone::Plain, line)], "Replace").declining("Keep Mine");
            question.hesitate();
            self.set_aside();
            return self.ask(view, Matter::Fill(Box::new(brings)), question);
        }
        self.fill_page(view, brings);
    }

    pub(super) fn fill_page(&mut self, view: View, brings: Bringing) {
        let Some(card) = self.starting.card.as_mut().filter(|card| card.turns().is_none()) else { return };
        match brings {
            Bringing::Link(link, unknown) => card.fill_in(&link, unknown.as_deref()),
            Bringing::Under(words) => card.add_under(&words),
        }
        let words = card.draft().words;
        self.starting.drafts.keep(&words);
        view.request_frame();
    }

    /// The page of new work with message `item` of a chat quoted on it, for
    /// the project that is in front.
    pub(super) fn new_work_with(&mut self, view: View, terminal: u32, item: &str) {
        let Some(message) = self.talks.message(&self.connection, terminal, item) else { return };
        let from = match message.of {
            Of::Said => "What was asked before".to_owned(),
            _ => crate::app::new_workspace::agent_title(&message.agent).map_or_else(|| "An answer".to_owned(), |agent| format!("{agent}’s answer")),
        };
        let quote = Quote { from, text: message.words, ..Quote::default() };
        self.starting.brings = Some((Instant::now(), Bringing::Under(format!("{}\n\n", quote.markdown().trim_end()))));
        self.new_selected_workspace(view);
        // A page that was open already was only gone back to.
        if self.starting.writing() {
            self.bring_to_page(view);
        }
    }

    /// A message of the person as a link that fills in the page of new work.
    pub(super) fn copy_as_link(&mut self, view: View, terminal: u32, item: &str) {
        let Some(message) = self.talks.message(&self.connection, terminal, item) else { return };
        let project = self.bar.as_ref().and_then(|bar| bar.projects.workspace(terminal).filter(|ws| !ws.temp).map(|ws| ws.root.clone())).and_then(|root| self.world().find(self.connection.name()).and_then(|here| here.name_of(&root)));
        let model = self.talks.model_of(&self.connection, terminal);
        match linked::made(&message.words, &message.agent, &model.unwrap_or_default(), &project.unwrap_or_default()) {
            Some(link) => self.link_copied(view, &link),
            None => self.toast_failed(view, "These words are too long for a link.".to_owned()),
        }
    }

    pub(super) fn link_copied(&mut self, view: View, link: &str) {
        let _ = view.set_pasteboard_text(link);
        self.toast(view, Some(crate::app::icons::Icon::Copy), "Copied as a link.".to_owned(), None);
    }

    /// The menu of what is written on the page of new work.
    pub(super) fn words_menu(&mut self, view: View) {
        let world = self.world();
        let Some(card) = &self.starting.card else { return };
        let mut menu = Menu::new();
        menu.copy();
        menu.paste();
        menu.rule();
        if let Some(link) = card.as_link(&world) {
            menu.add("Copy as a Link", Offer::Copy(link));
        }
        self.offer_at(view, menu, None);
    }
}

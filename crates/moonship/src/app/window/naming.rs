//! What an "@" names beside files, for the field it is written in: the
//! conversations each computer tells of, and the projects, the agents and the
//! computers there are. The open ones are known at once, the others are asked
//! for as an "@" begins, and kept for the next.
use super::*;
use crate::app::conversations::{Conversation, Conversations};
use crate::app::icons::Icon;
use crate::app::talk::{
    others::{Other, Others},
    pills::Talked,
};
use std::collections::HashSet;

/// So long what a computer told of its conversations is as good as new.
const FRESH: Duration = Duration::from_secs(20);

#[derive(Default)]
pub(super) struct Naming {
    /// What each computer told last, by its name.
    kept: HashMap<String, Kept>,
    /// The field that is told what comes.
    field: Option<Field>,
}

struct Kept {
    rows: Vec<Conversation>,
    coming: Option<Conversations>,
    asked: Instant,
}

#[derive(Clone)]
enum Field {
    Chat(Connection, u32),
    NewWork,
}

impl Viewer {
    /// An "@" that began has what it names, and what a computer tells of that
    /// later comes to the same field.
    pub(super) fn tend_names(&mut self, view: View) {
        let mut tell = false;
        let chat = self.talks.asks_others();
        if self.starting.card.as_mut().is_some_and(|card| card.asks_others()) {
            self.naming.field = Some(Field::NewWork);
            tell = true;
        } else if let Some((route, terminal)) = chat {
            self.naming.field = Some(Field::Chat(route, terminal));
            tell = true;
        }
        if tell {
            self.ask_names(view);
        }
        for kept in self.naming.kept.values_mut() {
            if kept.coming.as_mut().is_some_and(Conversations::poll)
                && let Some(told) = kept.coming.take()
            {
                // What was known stays where it could not be told anew.
                if told.error.is_none() {
                    kept.rows = told.rows;
                }
                tell = true;
            }
        }
        if tell {
            self.tell_names(view);
        }
    }

    /// The computers whose conversations a message to `here` can name, each
    /// with its list: the same one, and from this one all others, which are
    /// called there as they are here.
    fn named_from<'a>(&'a self, here: &'a str) -> impl Iterator<Item = (&'a str, &'a Connection, &'a Bar)> {
        let front = self.bar.as_ref().map(|bar| (self.connection.name(), &self.connection, bar));
        let others = self.fleet.every_bar().filter(|(.., ready)| *ready).map(|(name, route, bar, _)| (name, route, bar));
        front.into_iter().chain(others).filter(move |(name, ..)| *name == here || here == "local")
    }

    /// The computer that field's words go to.
    fn words_go_to(&self) -> Option<String> {
        Some(match self.naming.field.as_ref()? {
            Field::Chat(route, _) => route.name().to_owned(),
            Field::NewWork => self.starting.card.as_ref()?.others_of().0.to_owned(),
        })
    }

    fn ask_names(&mut self, view: View) {
        let Some(here) = self.words_go_to() else { return };
        let due = |name: &str| self.naming.kept.get(name).is_none_or(|kept| kept.coming.is_none() && kept.asked.elapsed() >= FRESH);
        let ask: Vec<(String, Connection, bool)> = self.named_from(&here).filter(|(name, ..)| due(name)).map(|(name, route, bar)| (name.to_owned(), route.clone(), !bar.projects.ready || bar.projects.conversations)).collect();
        for (name, route, able) in ask {
            let waker = view.waker();
            let coming = Conversations::new(route, able, move || waker.wake());
            let kept = self.naming.kept.entry(name).or_insert_with(|| Kept { rows: Vec::new(), coming: None, asked: Instant::now() });
            // One that cannot tell has said so already.
            (kept.asked, kept.coming) = (Instant::now(), Some(coming).filter(Conversations::waits));
        }
    }

    fn tell_names(&mut self, view: View) {
        let (Some(field), Some(here)) = (self.naming.field.clone(), self.words_go_to()) else { return };
        match field {
            Field::Chat(route, terminal) => {
                let root = self.bar_at(&route).and_then(|bar| bar.projects.workspace(terminal)).map(|ws| ws.root.clone());
                let others = self.others_for(&here, Some(terminal), root.as_deref());
                self.talks.knows_others(&route, terminal, std::rc::Rc::new(others));
            }
            Field::NewWork => {
                let root = self.starting.card.as_ref().and_then(|card| card.others_of().1.map(str::to_owned));
                let others = self.others_for(&here, None, root.as_deref());
                if let Some(card) = &mut self.starting.card {
                    card.knows_others(std::rc::Rc::new(others));
                }
            }
        }
        view.request_frame();
    }

    /// All of it for words that go to `here`: without the conversation of
    /// Terminal `own` there, which they are written in, and without the
    /// project at `root`, whose files stand there already.
    fn others_for(&self, here: &str, own: Option<u32>, root: Option<&str>) -> Others {
        let mut others = Others::default();
        for (name, _, bar) in self.named_from(here) {
            let on = (name != here).then(|| name.to_owned());
            let kept = self.naming.kept.get(name);
            others.coming |= kept.is_some_and(|kept| kept.coming.is_some());
            let rows = kept.map_or(&[][..], |kept| kept.rows.as_slice());
            others.talks.extend(talks_of(bar, rows, on.as_ref(), own.filter(|_| name == here)));
            if name == here {
                let mut roots: HashSet<&str> = root.into_iter().collect();
                let own = bar.projects.saved().filter(|ws| ws.own && roots.insert(&ws.root));
                others.projects = own.map(|ws| (ws.project.clone(), ws.root.clone())).collect();
                others.agents = bar.projects.profiles.iter().flatten().map(|profile| (profile.id.clone(), profile.title.clone(), Icon::agent(profile.agent.name()))).collect();
            } else {
                others.computers.push(name.to_owned());
            }
        }
        others.talks.sort_by_key(|other| std::cmp::Reverse(other.used));
        others
    }
}

/// The conversations of a computer that can be read: those open in its
/// Terminals, called as the list calls them, and those of `rows` it told of.
fn talks_of(bar: &Bar, rows: &[Conversation], on: Option<&String>, own: Option<u32>) -> Vec<Other> {
    let folders: HashMap<&str, &str> = bar.projects.saved().flat_map(|ws| bar.projects.held_in(ws).chain([ws.folder.as_str()]).map(|folder| (folder, ws.project.as_str()))).collect();
    let project = |folder: &str| folders.get(folder).copied().unwrap_or_else(|| folder.rsplit('/').find(|name| !name.is_empty()).unwrap_or(folder)).to_owned();
    let known: HashMap<(&str, &str), &Conversation> = rows.iter().map(|row| ((row.agent.as_str(), row.id.as_str()), row)).collect();
    let other = |name: String, agent: &str, session: &str, project: String, used: u64, open: bool| Other { talked: Talked { name, on: on.cloned(), agent: agent.to_owned(), session: session.to_owned() }, project, used, open };
    let mut seen: HashSet<(&str, &str)> = HashSet::new();
    let mut talks = Vec::new();
    for (id, session) in bar.talks() {
        let Some(agent) = bar.agent_in(*id).map(crate::agents::Agent::chat_name) else { continue };
        if bar.closes(*id) || bar.helper_chat(*id) || !seen.insert((agent, session)) || own == Some(*id) {
            continue;
        }
        let used = known.get(&(agent, session.as_str())).map_or(u64::MAX, |row| row.used / 1000);
        let folder = bar.projects.workspace(*id).map(|ws| ws.project.clone());
        talks.push(other(bar.name(*id).into_owned(), agent, session, folder.unwrap_or_default(), used, true));
    }
    for row in rows.iter().filter(|row| row.chat && !seen.contains(&(row.agent.as_str(), row.id.as_str()))) {
        let open = row.terminal.filter(|id| bar.ids().contains(id));
        if open.is_some() && open == own {
            continue;
        }
        let name = open.map_or_else(|| row.title.clone(), |id| bar.name(id).into_owned());
        talks.push(other(name, &row.agent, &row.id, project(&row.folder), row.used / 1000, open.is_some()));
    }
    talks
}

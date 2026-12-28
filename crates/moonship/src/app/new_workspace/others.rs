//! One task for more than one agent (0.52): those that start beside the one
//! the page has chosen, each with a model and an effort of its own and on a
//! branch of its own, all with the same words and files. Nothing of it shows
//! on the page before a second one is added in the picker of agents.
//!
//! On the page each has its number: 0 is the page's own, the others follow.
use super::*;
use crate::app::new_work::begin;

/// The most that start at once, the page's own among them: more are compared
/// by nobody.
const MOST: usize = crate::projects::abreast::MOST;

/// Why several agents need a branch each, where there can be none.
const GIT: &str = "Several agents need a project with Git: each works on a branch of its own.";

/// One of those that start.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Other {
    /// Its profile, and the agent of that by its program: another computer
    /// may have the one without the other.
    pub profile: String,
    pub agent: String,
    /// The model and effort it starts with.
    pub choice: Choice,
}

/// What an order is one of: the task the others were given too, by its key,
/// and who this one is among them, as its name and its branch end.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Among {
    pub key: String,
    pub who: String,
}

/// The task of an order that came back onto the page: started from there with
/// the words it had, it is one of that task again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Joins {
    pub key: String,
    pub root: String,
    pub words: String,
}

/// Whether one more can be added, as the picker offers it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Adds {
    /// Nothing is said of it.
    #[default]
    No,
    Yes,
    /// It cannot, for this.
    Not(String),
}

impl Other {
    /// With what its profile starts with.
    fn of(profile: &Profile) -> Self {
        let choice = Choice { model: profile.model.clone(), effort: profile.effort.clone(), ..Choice::default() };
        Self { profile: profile.id.clone(), agent: profile.agent.name().to_owned(), choice }
    }
}

/// Each by what tells it from the others, and no more: its agent, its account,
/// its model, its effort, as they stand in `all`; a number where two are the
/// same in all of it.
fn told_apart(all: &[[String; 4]]) -> Vec<String> {
    let mut said: Vec<String> = all.iter().map(|one| one[0].clone()).collect();
    for part in 1..4 {
        let before = said.clone();
        for (n, words) in said.iter_mut().enumerate() {
            let differs = (0..all.len()).any(|m| before[m] == before[n] && all[m][part] != all[n][part]);
            if differs && !all[n][part].is_empty() {
                *words = format!("{words} · {}", all[n][part]);
            }
        }
    }
    let before = said.clone();
    for (n, words) in said.iter_mut().enumerate() {
        let earlier = before[..n].iter().filter(|other| **other == before[n]).count();
        if earlier > 0 {
            *words = format!("{words} {}", earlier + 1);
        }
    }
    said
}

/// What the workspace of one of several is called: "Login fix · Codex", and
/// "Login fix 2 · Codex" where that is taken. A long name gives way at its
/// end, so that the workspace and its branch always end with who it is.
pub fn named(base: &str, nth: usize, who: &str) -> String {
    let end = if nth > 1 { format!(" {nth} · {who}") } else { format!(" · {who}") };
    let all: Vec<&str> = vt::graphemes(base.trim()).collect();
    let cut = |keep: usize| if keep == all.len() { all.concat() } else { format!("{}…", all[..keep].concat().trim_end()) };
    let fits = |name: &String| name.len() <= 512 && workspaces::slug(name).ends_with(&workspaces::slug(who));
    (1..=all.len()).rev().map(|keep| cut(keep) + &end).find(fits).unwrap_or_else(|| who.to_owned())
}

/// The agent of a profile that is not in the list any more, by its id.
fn program_of(profile: &str) -> &str {
    profile.split('@').next().unwrap_or_default()
}

/// The branch of one of several, where its name was written on the page.
pub(super) fn branch_for(branch: &str, who: &str) -> String {
    format!("{branch}-{}", workspaces::slug(who))
}

/// What an order that came to nothing goes back onto the page with: the name
/// of the branch as it was written there, and the task it was one of.
pub(super) fn came_back(order: &Order) -> (Option<String>, Option<Joins>) {
    let Some(among) = &order.among else { return (order.branch.clone(), None) };
    let end = branch_for("", &among.who);
    let branch = order.branch.as_ref().map(|branch| branch.strip_suffix(&end).unwrap_or(branch).to_owned());
    (branch, Some(Joins { key: among.key.clone(), root: order.source.root.clone(), words: order.words.clone() }))
}

/// The same on another computer, which offers `profiles`: by the same profile,
/// else by the first of that agent as it is set up there. One whose agent is
/// not there keeps its place, and the page says so.
pub(super) fn there(others: &[Other], profiles: &[Profile]) -> Vec<Other> {
    let find = |other: &Other| {
        let of = |profile: &&Profile| profile.agent.name() == other.agent;
        if profiles.iter().filter(of).any(|profile| profile.id == other.profile) {
            return other.clone();
        }
        profiles.iter().find(of).map_or_else(|| other.clone(), Other::of)
    };
    others.iter().map(find).collect()
}

impl NewWorkspace {
    pub(super) fn profile_of(&self, id: &str) -> Option<&Profile> {
        self.profiles.as_ref()?.iter().find(|profile| profile.id == id)
    }

    /// Whether its computer read the profile as signed out.
    pub(super) fn is_out(&self, id: &str) -> bool {
        matches!(self.connection.reading(id), Some(Told::Problem(Problem::SignedOut)))
    }

    /// Whether nothing its computer read of the profile keeps it from a
    /// start.
    pub(super) fn is_free(&self, id: &str) -> bool {
        !self.is_out(id) && self.used_up_of(id).is_none()
    }

    /// Whether more than one agent starts.
    pub fn with_others(&self) -> bool {
        !self.others.is_empty()
    }

    /// All that start, by their numbers.
    pub(super) fn each(&self) -> Vec<Other> {
        let own = match &self.lacks {
            Some(lacks) => Other { agent: lacks.clone(), ..Other::default() },
            None => Other { profile: self.profile.clone(), agent: self.agent.clone(), choice: self.choice.clone() },
        };
        std::iter::once(own).chain(self.others.iter().cloned()).collect()
    }

    /// Who each of them is among them, as its name and its branch end.
    pub(super) fn whos(&self) -> Vec<String> {
        told_apart(&self.each().iter().map(|one| self.says_of(&one.profile, &one.agent, &one.choice)).collect::<Vec<_>>())
    }

    /// What there is to tell one of them by: its agent, its account, its model
    /// and its effort, each empty where it is the agent's own.
    fn says_of(&self, profile: &str, agent: &str, choice: &Choice) -> [String; 4] {
        let account = self.profile_of(profile).map(|profile| visible(&profile.name)).unwrap_or_default();
        let [model, effort] = self.labels_of(agent, choice);
        [title(agent).to_owned(), account, model, effort]
    }

    /// Whether all that start open as chats.
    pub(super) fn all_chats(&self) -> bool {
        self.chat && self.can_chat() && self.others.iter().all(|other| self.chat_agents.contains(&other.agent))
    }

    /// Whether one more agent can be given the task, as the picker offers it:
    /// with the reason where it cannot. Of a page that starts nobody, or a
    /// Terminal only, nothing is said, nor on a computer without profiles.
    pub fn adds(&self, world: &World<'_>) -> Adds {
        let nobody = self.aim.turn.is_some() || self.agent.is_empty() && self.lacks.is_none();
        if nobody || self.profiles.as_ref().is_none_or(Vec::is_empty) {
            return Adds::No;
        }
        match self.several_refused(world.bar(&self.aim.at)) {
            Some(why) => Adds::Not(why),
            None if self.others.len() + 1 >= MOST => Adds::Not("Four agents at once are the most.".into()),
            None => Adds::Yes,
        }
    }

    /// Why no more than one agent can start here, where that is so: each of
    /// several works on a branch of its own.
    fn several_refused(&self, bar: &Bar) -> Option<String> {
        // One of before 0.52 makes each by itself, and knows nothing of the
        // others.
        if bar.projects.ready && bar.projects.abreast.is_none() {
            return Some(format!("Update Moonship on {} to give one task to several agents.", self.computer()));
        }
        let Some(source) = &self.source else {
            let there = match self.aim.kind {
                Kind::New => true,
                Kind::Existing => !matches!(self.aim.on, On::Nothing | On::Lost(_)),
                Kind::NoProject => false,
            };
            return Some(if there { "Once the project is there several agents can have one task.".into() } else { GIT.into() });
        };
        if let Some(stuck) = self.several.as_ref().and_then(Several::stuck) {
            return Some(stuck);
        }
        if !source.git {
            return Some(GIT.into());
        }
        if matches!(self.place, Place::Work(_)) {
            return Some("Each of several agents works on a branch of its own: choose another place first.".into());
        }
        // What a link was about is fetched by the first start, and the others
        // would begin somewhere else.
        if [&self.place, &self.kept_from].iter().any(|place| matches!(place, Place::Wanted(_))) {
            return Some("Choose a branch of this project for several agents to start from.".into());
        }
        (!self.branching()).then(|| "Several agents need a first commit to start from: each works on a branch of its own.".into())
    }

    /// What it costs, said before the start.
    pub(super) fn at_once(&self) -> Option<String> {
        self.with_others().then(|| format!("{} agents work on it at once.", self.others.len() + 1))
    }

    /// What is in the way of several, and what they need first.
    pub(super) fn several_note(&self, bar: &Bar, written: bool) -> Option<Says> {
        if !self.with_others() {
            return None;
        }
        if let Some(why) = self.several_refused(bar) {
            return Some(Says::warns(why).next("Use One Agent", Do::OneAgent));
        }
        if let Some(other) = self.others.iter().find(|other| self.profile_of(&other.profile).is_none()) {
            return Some(Says::warns(format!("{} is not on {}.", title(&other.agent), self.computer())).next(sentence::AGENT, Do::Agent));
        }
        // Agents without a word would all begin with nothing to do: one alone
        // is told what in its own Terminal.
        let nothing = !written && self.composer.editor.heard.is_none();
        nothing.then(|| Says::plain(format!("{} agents work on it at once, each with the same words.", self.others.len() + 1)).next("Write It", Do::Shorten))
    }

    /// The chip a step to the agents is about: the first of them that is not
    /// on their computer.
    pub(super) fn not_there(&self) -> Part {
        let other = self.others.iter().position(|other| self.profile_of(&other.profile).is_none());
        other.filter(|_| self.lacks.is_none()).map_or(Part::Agent, |n| Part::Other(n + 1))
    }

    /// While there are others the work goes to a new branch, and where it
    /// went before once there are none.
    pub(super) fn keep_branch(&mut self) {
        if self.others.is_empty() {
            if let Some(before) = self.before_others.take() {
                self.options &= before.branches();
                self.place = before;
            }
        } else if self.source.is_some() && !self.place.branches() && !matches!(self.place, Place::Work(_)) {
            self.before_others = Some(std::mem::replace(&mut self.place, self.kept_from.clone()));
        }
    }

    /// Adds one that gets the task too: the one chosen for it, else the next
    /// that can start. Its number; none where none can be added.
    pub fn add_other(&mut self, world: &World<'_>, chosen: Option<&Chosen>) -> Option<usize> {
        if self.adds(world) != Adds::Yes {
            return None;
        }
        let other = match chosen {
            Some(chosen) => self.other_of(chosen)?,
            None => self.next_other()?,
        };
        self.others.push(other);
        (self.says, self.composer.menu) = (None, None);
        self.keep_branch();
        Some(self.others.len())
    }

    /// The one the picker chose: none for a Terminal only.
    fn other_of(&self, chosen: &Chosen) -> Option<Other> {
        let profile = self.profile_of(chosen.profile.as_deref()?)?;
        let choice = Choice { model: chosen.model.clone(), effort: chosen.effort.clone(), ..Choice::default() };
        Some(Other { choice, ..Other::of(profile) })
    }

    /// Who is added where nobody was chosen: an agent that is not among them,
    /// else another account, else the page's own once more. What is signed
    /// out, used up or left out of the pickers is passed over.
    fn next_other(&self) -> Option<Other> {
        let (all, each) = (self.profiles.as_deref()?, self.each());
        let free = || all.iter().filter(|profile| !profile.hidden && self.is_free(&profile.id));
        let agent = free().find(|profile| !each.iter().any(|one| one.agent == profile.agent.name()));
        let account = || free().find(|profile| !each.iter().any(|one| one.profile == profile.id));
        agent.or_else(account).or_else(|| self.chosen_profile()).or_else(|| all.first()).map(Other::of)
    }

    /// Takes what the picker chose for the one with this number. A Terminal
    /// only is nobody to give a task to.
    pub(super) fn take_other(&mut self, n: usize, chosen: &Chosen) {
        let Some(other) = self.other_of(chosen) else { return };
        if let Some(there) = self.others.get_mut(n - 1) {
            *there = other;
            self.says = None;
        }
    }

    /// The picker is of this chip from now.
    pub fn pick(&mut self, part: Part) {
        self.picks = Some(if let Part::Other(n) = part { n } else { 0 });
    }

    pub fn unpick(&mut self) {
        self.picks = None;
    }

    pub fn picking(&self) -> bool {
        self.picks.is_some()
    }

    /// What is chosen for the one the picker is of.
    pub fn chosen_now(&self) -> Chosen {
        match self.picks.and_then(|n| self.others.get(n.checked_sub(1)?)) {
            Some(other) => Chosen { profile: Some(other.profile.clone()), model: other.choice.model.clone(), effort: other.choice.effort.clone() },
            None => self.chosen(),
        }
    }

    /// The page starts one again: its own.
    pub(super) fn one_agent(&mut self) {
        self.others.clear();
        (self.joins, self.says, self.hover) = (None, None, None);
        self.keep_branch();
    }

    /// The one with this number does not start. Where that is the page's own
    /// the next is it from then on.
    pub(super) fn less(&mut self, n: usize) {
        if self.others.len() < n.max(1) {
            return;
        }
        if n > 0 {
            self.others.remove(n - 1);
        } else {
            let next = self.others.remove(0);
            self.by_hand = true;
            if self.profile_of(&next.profile).is_some() {
                self.lacks = None;
                self.take_profile(next.profile.clone());
                self.choice = next.choice;
            } else {
                self.lacks = Some(next.agent.clone());
            }
            self.hand = Some((next.profile, next.agent));
        }
        (self.says, self.hover) = (None, None);
        self.keep_branch();
    }

    /// The order for one of the others, with all that `own` has but who does
    /// it.
    fn order_of(&self, other: &Other, own: &Order) -> Order {
        let profile = self.profile_of(&other.profile);
        // As of the page's own: what differs from the profile's, or what its
        // computer may not have as that yet.
        let says = profile.is_some_and(|profile| profile.just_set || other.choice.model != profile.model || other.choice.effort != profile.effort);
        Order {
            agent: other.agent.clone(),
            profile: other.profile.clone(),
            chat: self.chat && self.chat_agents.contains(&other.agent),
            choice: if says { other.choice.clone() } else { Choice::default() },
            default: profile.is_some_and(|profile| other.choice.model.is_empty() && (profile.just_set || !profile.model.is_empty())),
            ..own.clone()
        }
    }

    /// What a press on Start asks for: an order for each agent, in the order
    /// of their chips. Who each is among them is said once it is known who
    /// starts (`tell_apart`): another may in the place of one whose plan is
    /// used up.
    pub fn orders(&self, world: &World<'_>) -> Vec<Order> {
        let own = self.order(world);
        let same = |joins: &&Joins| joins.root == own.source.root && joins.words == own.words;
        let joins = self.joins.as_ref().filter(|_| own.place.branches() && own.begins.is_none()).filter(same);
        if self.others.is_empty() && joins.is_none() {
            return vec![own];
        }
        let key = joins.map_or_else(begin::key, |joins| joins.key.clone());
        let others: Vec<Order> = self.others.iter().map(|other| self.order_of(other, &own)).collect();
        std::iter::once(own).chain(others).map(|order| Order { among: Some(Among { key: key.clone(), who: String::new() }), ..order }).collect()
    }

    /// Says in each order of one task who it is among them, as its workspace
    /// is called by and its branch ends with.
    pub fn tell_apart(&self, orders: &mut [Order]) {
        let says = |order: &Order| match self.profile_of(&order.profile) {
            Some(profile) => {
                // An order that names neither starts the profile as it is.
                let own = order.choice.model.is_empty() && order.choice.effort.is_empty() && !order.default;
                let choice = if own { Other::of(profile).choice } else { order.choice.clone() };
                self.says_of(&profile.id, profile.agent.name(), &choice)
            }
            None => self.says_of("", program_of(&order.profile), &order.choice),
        };
        let whos = told_apart(&orders.iter().map(says).collect::<Vec<_>>());
        for (order, who) in orders.iter_mut().zip(whos) {
            let Some(among) = &mut order.among else { continue };
            order.branch = order.branch.as_ref().map(|branch| branch_for(branch, &who));
            among.who = who;
        }
    }

    /// Whether an order that came to nothing is of the task the page came
    /// back with, and nothing was written there since.
    pub fn comes_back_with(&self, order: &Order) -> bool {
        self.joins.as_ref().zip(order.among.as_ref()).is_some_and(|(joins, among)| {
            joins.key == among.key && joins.root == order.source.root && joins.words == order.words && self.composer.words_to_go().trim() == joins.words
        })
    }

    /// Takes the agent of an order that came to nothing onto the page as well,
    /// beside those on it: whether there was room.
    pub fn failed_too(&mut self, order: &Order) -> bool {
        if self.others.len() + 1 >= MOST {
            return false;
        }
        let mut other = match self.profile_of(&order.profile) {
            Some(profile) => Other::of(profile),
            // One that is gone since keeps its place, and the page says so.
            None => Other { profile: order.profile.clone(), agent: program_of(&order.profile).to_owned(), choice: Choice::default() },
        };
        if !order.choice.model.is_empty() || order.default {
            other.choice = order.choice.clone();
        }
        self.others.push(other);
        self.keep_branch();
        true
    }

    /// The card of the page, which the picker of agents hangs under.
    pub fn card_rect(&self, world: &World<'_>, room: Room) -> Rect {
        self.form(world, room).card.rect
    }
}

//! Moonship in the agents of every computer (ADR 0072), as the window sees
//! to it: what the Sidebar says of it, the card that asks about all of them
//! at once, and what a computer that was away is told as it comes back.
use super::*;
use crate::app::agents::Set;
use crate::app::computers::Others;
use crate::app::icons::Icon;
use crate::app::setting_up::{Goes, Machine as Of, Outcome, Reach as How, SettingUp, State, Told};
use crate::chat::js::J;

/// How long the computers that lack it stay the same ones before the
/// Sidebar tells of them, as the ones with an older Moonship.
const SETTLES: Duration = Duration::from_secs(3);

#[derive(Default)]
pub(super) struct SetUps {
    ways: Option<(mpsc::Sender<Heard>, mpsc::Receiver<Heard>)>,
    /// Those that lack it, and since when they are the same ones.
    lack: Option<(Vec<String>, Instant)>,
    offered: Vec<String>,
    /// Those that answer, and were told what they are owed.
    told: HashSet<String>,
    /// Those of which it is being noted what the person ticked as they added
    /// them: they are told after that.
    noting: HashSet<String>,
    /// Those of the card that something else is under way for before they
    /// are asked: a newer Moonship, or a note that they are owed it.
    under_way: HashSet<String>,
    /// Codex is still to be told of the hook, on one of those the card set
    /// up.
    asks: bool,
}

/// What came of something that was said to a computer, by its name.
enum Heard {
    /// Its files, for the card's Details.
    Files(String, String),
    /// It was set up for the card.
    Went(String, Result<String, String>),
    /// Something the card does not tell of did not go.
    Failed(String, String),
    /// What the person ticked as they added it is noted.
    Noted(String, Result<(), String>),
}

/// Whether an answer says that Codex is still to be told of the hook, and
/// that no chat said so before.
fn asks(answer: &str) -> bool {
    let told = J::parse(answer).and_then(|answer| Told::read(&answer.get(crate::agents::setup::LISTED)?.text()));
    told.is_some_and(|told| told.rows.iter().any(|row| row.state == State::Asks && !row.heard))
}

/// What an answer says of files that could not be put: a sentence.
fn failed(answer: &str) -> Option<String> {
    let told = J::parse(answer)?;
    let why: Vec<String> = told.arr("files").iter().filter_map(|file| Some(format!("Cannot change {}: {}", file.str("shown")?, file.str("why")?))).collect();
    let more = why.len().checked_sub(1)?;
    let first = why.first()?.trim_end_matches('.');
    Some(match more {
        0 => format!("{first}."),
        1 => format!("{first}. Nor one more file."),
        n => format!("{first}. Nor {n} more files."),
    })
}

impl Fleet {
    /// The computers that lack it and were not told no, this one first,
    /// once they are the same ones for a moment.
    fn lack(&mut self, lack: Vec<String>, now: Instant) -> Option<Others> {
        let coming = self.hosts.iter().any(|host| host.state == "connecting");
        let ups = &mut self.set_ups;
        let since = match &ups.lack {
            Some((names, since)) if *names == lack => *since,
            _ => ups.lack.insert((lack.clone(), now)).1,
        };
        // One that has it now goes from what is offered at once.
        ups.offered.retain(|name| lack.contains(name));
        if !coming && now.saturating_duration_since(since) >= SETTLES {
            ups.offered = lack;
        }
        (!ups.offered.is_empty()).then(|| Others::Lack(ups.offered.clone()))
    }
}

impl Viewer {
    /// The way to a computer and its list, by its name; and whether it
    /// answers now.
    pub(in crate::app::window) fn heard_of(&self, name: &str) -> Option<(&Connection, &Bar, bool)> {
        if self.connection.name() == name {
            return self.bar.as_ref().map(|bar| (&self.connection, bar, !self.connection.stale()));
        }
        self.fleet.others.get(name).filter(|parked| parked.told).map(|parked| (&parked.connection, &parked.bar, parked.ready()))
    }

    /// How the agents of a computer that answers are set up, as it told it.
    fn set_up_of(&self, name: &str) -> Option<&Told> {
        self.heard_of(name).filter(|(.., ready)| *ready).and_then(|(_, bar, _)| bar.projects.set_up.as_ref())
    }

    /// The computers as the card tells of them: this one first.
    pub(in crate::app::window) fn set_up_machines(&self) -> Vec<Of> {
        let title = if cfg!(target_os = "macos") { "This Mac" } else { "This computer" };
        let mut all = vec![Of { name: "local".into(), title: title.into(), reach: How::There, told: self.set_up_of("local").cloned() }];
        for machine in self.fleet.machines(&self.connection) {
            let told = self.set_up_of(&machine.name).cloned();
            let reach = match (&machine.link, &machine.refused) {
                (Link::Incoming | Link::Known(_), _) => continue,
                (Link::Placing(now), _) => How::Updates(computers::step(*now)),
                (Link::Online, _) if told.is_some() => How::There,
                // It has this one, whose list is still on its way.
                _ if self.fleet.brought(&machine.name) => How::Updates(computers::step(Step::Connecting)),
                (Link::Online, Some(why)) => How::NotUpdated(why.clone()),
                (Link::Online, None) if machine.older.is_some() => How::Older,
                (Link::Online, None) => How::There,
                _ => How::Away,
            };
            all.push(Of { title: machine.name.clone(), name: machine.name, reach, told });
        }
        all
    }

    /// What the Sidebar says of it: which computers lack it. Nothing in a
    /// window of its own.
    pub(super) fn lack_set_up(&mut self, now: Instant) -> Option<Others> {
        if !self.main() {
            return None;
        }
        let names = std::iter::once("local".to_owned()).chain(self.fleet.hosts.iter().map(|host| host.name.clone()));
        let lack = names.filter(|name| self.set_up_of(name).is_some_and(|told| told.offered())).collect();
        self.fleet.lack(lack, now)
    }

    /// Has `work` done beside the window, and what comes of it heard here.
    fn beside(&mut self, view: View, work: impl FnOnce() -> Option<Heard> + Send + 'static) {
        let (tell, _) = self.fleet.set_ups.ways.get_or_insert_with(mpsc::channel);
        let (tell, waker) = (tell.clone(), view.waker());
        let _ = std::thread::Builder::new().name("agent-setup".into()).spawn(move || {
            if let Some(heard) = work()
                && tell.send(heard).is_ok()
            {
                waker.wake();
            }
        });
    }

    /// Says something to the Core of a computer, where it is heard; what
    /// does not go is told in a line.
    fn say_to(&mut self, view: View, name: &str, words: &[&str]) {
        let Some((connection, ..)) = self.heard_of(name) else { return };
        let (connection, name, words) = (connection.clone(), name.to_owned(), words.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>());
        self.beside(view, move || {
            let words: Vec<&str> = words.iter().map(String::as_str).collect();
            connection.set_up(&words).err().map(|why| Heard::Failed(name, why))
        });
    }

    /// The card that asks whether to set up the agents of every computer,
    /// wherever a person asked for it.
    pub(in crate::app::window) fn ask_about_agents(&mut self, view: View) {
        if !self.main() {
            return self.have_main(view, false, |main, view| main.ask_about_agents(view));
        }
        let machines = self.set_up_machines();
        for of in machines.iter().filter(|of| of.reach == How::There) {
            let Some((connection, ..)) = self.heard_of(&of.name) else { continue };
            let (connection, name) = (connection.clone(), of.name.clone());
            self.beside(view, move || connection.set_up(&["status"]).ok().map(|answer| Heard::Files(name, answer)));
        }
        self.fleet.set_ups.under_way.clear();
        self.fleet.set_ups.asks = false;
        self.setting_up = Some(SettingUp::new(machines));
        view.request_frame();
    }

    pub(in crate::app::window) fn put_away_set_up(&mut self, view: View) {
        if self.setting_up.take().is_some() {
            native::set_pointer(Pointer::Arrow);
            view.request_frame();
        }
    }

    /// Every event for what is in front, while the card shows, whichever page
    /// is under it: nothing typed goes past it, a click beside it or a
    /// command puts it away.
    pub(in crate::app::window) fn set_up_input(&mut self, view: View, event: &Event) -> bool {
        let Some(card) = &mut self.setting_up else { return false };
        let (size, scale) = (self.size, self.glyphs.scale);
        match event {
            // A history is never emptied out of sight.
            Event::Command(number) if Command::numbered(*number) == Some(Command::ClearScrollback) => return true,
            Event::Command(number) => {
                let command = Command::numbered(*number);
                self.put_away_set_up(view);
                // Close closes what is in front, as ⌘W closes a sheet.
                return matches!(command, Some(Command::CloseTerminal));
            }
            Event::Mouse(mouse) if mouse.kind == MouseKind::Down && !card.inside(mouse.x, mouse.y, size, scale) => {
                self.put_away_set_up(view);
                return true;
            }
            Event::Key(_) | Event::Mouse(_) | Event::Left | Event::Scroll(_) => {}
            Event::Text(_) | Event::Paste(_) | Event::Marked { .. } | Event::Drop { .. } | Event::Copy => {
                if matches!(event, Event::Copy) && std::mem::take(&mut self.copy_wanted) {
                    reply_text("");
                }
                return true;
            }
            _ => return false,
        }
        let outcome = card.input(event, size, scale);
        view.request_frame();
        match outcome {
            Outcome::Stay => {}
            Outcome::Close => self.put_away_set_up(view),
            Outcome::Go => self.set_up_all(view),
            Outcome::Again(name) => {
                self.fleet.set_ups.under_way.remove(&name);
                if let Some(card) = &mut self.setting_up {
                    card.goes(&name, Goes::Wanted);
                }
                self.tend_set_ups(view);
            }
        }
        true
    }

    /// The person said yes: to these computers, and no to the others. This
    /// one keeps what those are owed that are away, and whether it holds for
    /// those that come later.
    fn set_up_all(&mut self, view: View) {
        let Some(card) = &mut self.setting_up else { return };
        let (yes, no) = card.chosen();
        let later = card.later();
        for name in &yes {
            card.goes(name, Goes::Wanted);
        }
        self.say_to(view, "local", &["others", if later { "all" } else { "some" }]);
        for name in no {
            match self.set_up_of(&name).is_some() {
                true => self.say_to(view, &name, &["no"]),
                false => self.say_to(view, "local", &["others", "no", &name]),
            }
        }
        self.tend_set_ups(view);
    }

    /// Looks at how all of it stands: what was heard, what the card waits
    /// for, and who came back.
    pub(super) fn tend_set_ups(&mut self, view: View) {
        if !self.main() {
            return;
        }
        let heard: Vec<Heard> = self.fleet.set_ups.ways.iter().flat_map(|(_, heard)| heard.try_iter()).collect();
        for heard in heard {
            view.request_frame();
            match (heard, &mut self.setting_up) {
                (Heard::Files(name, answer), Some(card)) => card.files(&name, &answer),
                (Heard::Went(name, went), Some(card)) => {
                    self.fleet.set_ups.asks |= went.as_deref().is_ok_and(asks);
                    let why = went.map_or_else(Some, |answer| failed(&answer));
                    card.goes(&name, why.map_or(Goes::Done, Goes::Failed));
                }
                (Heard::Went(name, Err(why)) | Heard::Failed(name, why), _) => {
                    self.toast_failed(view, format!("The agents on {} were not set up. {why}", Self::set_up_place(&name)));
                }
                (Heard::Noted(name, went), _) => {
                    self.fleet.set_ups.noting.remove(&name);
                    if let Err(why) = went {
                        self.toast_failed(view, format!("The agents on {} were not set up. {why}", Self::set_up_place(&name)));
                    }
                }
                _ => {}
            }
        }
        // A computer that is added has its agents set up as these are.
        let holds = self.set_up_holds();
        if let Some(card) = &mut self.computers {
            card.sets_up = holds;
        }
        if self.setting_up.is_some() || self.screen.is_some() {
            let machines = self.set_up_machines();
            if let Some(screen) = &mut self.screen {
                let said = crate::app::setting_up::summed(&machines);
                if screen.set_up != said {
                    screen.set_up = said;
                    view.request_frame();
                }
            }
            if self.setting_up.as_mut().is_some_and(|card| card.take(machines)) {
                view.request_frame();
            }
            self.tend_set_up_card(view);
        }
        self.give_owed(view);
    }

    /// Asks each computer the card waits for once it can be: one with an
    /// older Moonship is updated first, and of one that is away this
    /// computer notes that it is owed it.
    fn tend_set_up_card(&mut self, view: View) {
        let Some(card) = &mut self.setting_up else { return };
        let later = card.later();
        for (name, reach) in card.wanted() {
            match reach {
                How::There => {
                    let Some((connection, ..)) = self.heard_of(&name) else { continue };
                    let (connection, of) = (connection.clone(), name.clone());
                    // What it is told now it is not told again as one that
                    // came back.
                    self.fleet.set_ups.told.insert(name.clone());
                    if let Some(card) = &mut self.setting_up {
                        card.goes(&name, Goes::Runs);
                    }
                    self.beside(view, move || Some(Heard::Went(of, connection.set_up(if later { &["yes", "later"] } else { &["yes"] }))));
                }
                How::Older if self.fleet.set_ups.under_way.insert(name.clone()) => self.update_moonship(view, vec![name]),
                How::Away if self.fleet.set_ups.under_way.insert(name.clone()) => self.say_to(view, "local", &["others", "yes", &name]),
                _ => {}
            }
        }
        let over = self.setting_up.as_ref().and_then(SettingUp::over);
        if let Some(n) = over {
            self.put_away_set_up(view);
            let mut words = match n {
                0 => return,
                1 => "Your agents are set up".to_owned(),
                n => format!("Your agents are set up on {n} computers"),
            };
            if self.fleet.set_ups.asks {
                words += ". Codex asks once whether it may run Moonship’s hook.";
            }
            self.toast(view, Some(Icon::Check), words, None);
        }
    }

    /// Whether the person said yes of this computer's agents.
    fn set_up_holds(&self) -> bool {
        self.set_up_of("local").is_some_and(|told| told.said == Some(true))
    }

    /// The person added a computer: whether its agents are set up too, as
    /// they `ticked` it; none where they left it as it stood. It is told as
    /// soon as that is noted, or as it comes back.
    pub(in crate::app::window) fn set_up_with(&mut self, view: View, name: &str, ticked: Option<bool>) {
        let holds = self.set_up_holds();
        let yes = ticked.unwrap_or(holds);
        // Left out where none is set up, it says nothing of that computer.
        let Some((here, ..)) = self.heard_of("local").filter(|_| yes || holds) else { return };
        let (here, name) = (here.clone(), name.to_owned());
        self.fleet.set_ups.noting.insert(name.clone());
        self.beside(view, move || {
            let went = here.set_up(&["others", if yes { "yes" } else { "no" }, &name]).map(drop);
            Some(Heard::Noted(name, went))
        });
    }

    /// A computer that was removed is owed nothing.
    pub(in crate::app::window) fn not_owed(&mut self, view: View, name: &str) {
        self.say_to(view, "local", &["others", "told", name]);
    }

    /// Tells each computer that came what the person said of it while it was
    /// away, or of those that come later: without a word, but for what does
    /// not go.
    fn give_owed(&mut self, view: View) {
        let there: HashSet<String> = self.fleet.hosts.iter().map(|host| host.name.clone()).filter(|name| self.set_up_of(name).is_some()).collect();
        self.fleet.set_ups.told.retain(|name| there.contains(name));
        let Some((here, ..)) = self.heard_of("local") else { return };
        let here = here.clone();
        for name in there {
            // One that is just being added is told once its tick is noted.
            if self.fleet.set_ups.told.contains(&name) || self.fleet.set_ups.noting.contains(&name) || self.fleet.adding(&name) {
                continue;
            }
            let Some((there, ..)) = self.heard_of(&name) else { continue };
            let (here, there) = (here.clone(), there.clone());
            let wants = self.set_up_of(&name).is_some_and(|told| told.said.is_none() && told.lacks() > 0);
            self.fleet.set_ups.told.insert(name.clone());
            self.beside(view, move || owe(&here, &there, name, wants));
        }
    }

    /// What a button of how Moonship is set up does, on the page of
    /// `computer`.
    pub(in crate::app::window) fn press_set_up(&mut self, view: View, computer: &str, set: Set) {
        match set {
            Set::All => self.ask_about_agents(view),
            Set::Put(id) => self.say_to(view, computer, &["put", &id]),
            Set::Keep(path) => self.say_to(view, computer, &["keep", &path]),
            Set::Use(path) => self.say_to(view, computer, &["use", &path]),
            Set::Approve(id) => self.approve_hook(view, computer, &id),
            Set::Away => self.ask_to_take_out(view, computer),
        }
    }

    /// How a sentence calls a computer.
    fn set_up_place(name: &str) -> String {
        if name == "local" { crate::app::agents::this_place().to_owned() } else { crate::app::text_field::visible(name) }
    }

    /// Asks whether Moonship is to go out of the agents of a computer: of
    /// the others too, where the box says so.
    fn ask_to_take_out(&mut self, view: View, computer: &str) {
        let others = self.others_set_up(computer).len();
        let words = Words { card: "take out", cancel: "cancel", accept: "take-out" };
        let lines = vec![
            (Tone::Plain, "Its skill, its hooks, the mod of Claude Code and the extension of Pi go.".to_owned()),
            (Tone::Plain, "Its MCP servers leave the list of Codex. What you set up in your agents yourself stays.".to_owned()),
        ];
        let mut question = Question::new(words, format!("Take Moonship out of the agents on {}?", Self::set_up_place(computer)), lines, "Take Out");
        question.check = match others {
            0 => None,
            1 => Some(("Also on the other computer".to_owned(), false)),
            n => Some((format!("Also on the {n} other computers"), false)),
        };
        self.ask(view, confirm::Matter::TakeOut(computer.to_owned()), question);
    }

    /// The other computers that answer and have something of Moonship's in
    /// their agents.
    fn others_set_up(&self, computer: &str) -> Vec<String> {
        let machines = self.set_up_machines();
        machines.into_iter().filter(|of| of.name != computer && of.told.as_ref().is_some_and(|told| told.rows.iter().any(|row| row.state != State::Never))).map(|of| of.name).collect()
    }

    pub(in crate::app::window) fn take_moonship_out(&mut self, view: View, computer: String, all: bool) {
        let others = if all { self.others_set_up(&computer) } else { Vec::new() };
        for name in others.into_iter().chain([computer]) {
            self.say_to(view, &name, &["away"]);
        }
    }

    /// Codex itself, on its own page: it asks at its start whether it may
    /// run a hook it was not told of.
    fn approve_hook(&mut self, view: View, computer: &str, id: &str) {
        let Some(profile) = self.agents_card.as_ref().and_then(|card| card.section()).and_then(|section| section.profile(id)).cloned() else { return };
        self.close_agents_card(view);
        self.sign_in_there(view, computer, &profile);
    }

    /// The profile of Codex that the chat of a Terminal runs in, where Codex
    /// is still to be told whether it may run Moonship's hook.
    fn unapproved_there(&self, terminal: u32) -> Option<(&crate::app::new_tab::Profile, &crate::app::setting_up::Row)> {
        let profile = self.bar.as_ref()?.profile_of(terminal)?;
        let row = self.set_up_of(self.connection.name())?.row(&profile.id)?;
        (row.state == State::Asks).then_some((profile, row))
    }

    /// Hands it to the chats, one of which says it, once.
    pub(in crate::app::window) fn tell_chats_of_hook(&self) {
        self.talks.unapproved(&self.connection, |terminal| self.unapproved_there(terminal).is_some_and(|(_, row)| !row.heard));
    }

    /// Codex beside its chat, where it asks.
    pub(in crate::app::window) fn approve_there(&mut self, view: View, terminal: u32) {
        let Some(profile) = self.unapproved_there(terminal).map(|(profile, _)| profile.clone()) else { return };
        self.open_profile_in(view, None, &profile, false, (&profile.model, &profile.effort));
    }

    /// A chat said it, and its person went on.
    pub(in crate::app::window) fn heard_of_hook(&mut self, view: View, terminal: u32) {
        let Some(id) = self.unapproved_there(terminal).map(|(profile, _)| profile.id.clone()) else { return };
        let name = self.connection.name().to_owned();
        self.say_to(view, &name, &["heard", &id]);
    }

    /// The × of the Sidebar's line: a no for the computers it names, for
    /// good. Settings goes on offering it.
    pub(super) fn put_lack_away(&mut self, view: View, names: &[String]) {
        for name in names {
            self.say_to(view, name, &["no"]);
        }
        self.fleet.set_ups.offered.clear();
    }

    pub(in crate::app::window) fn draw_set_up(&self, marks: &mut Vec<Mark<'_>>) {
        let Some(card) = &self.setting_up else { return };
        card.step(self.turned_step());
        card.draw(self.size, self.glyphs.scale, &self.theme, marks);
    }
}

/// Says to `there`, a computer called `name`, what `here` keeps that it is
/// owed; else, where it `wants` it, that it joins those of a person whose yes
/// holds for computers that come later.
fn owe(here: &Connection, there: &Connection, name: String, wants: bool) -> Option<Heard> {
    let kept = J::parse(&here.set_up(&["status"]).ok()?)?;
    let others = kept.get("others")?;
    let owed = others.get("owed").and_then(|owed| owed.str(&name)).map(str::to_owned);
    let word = owed.clone().or_else(|| (wants && others.flag("all")).then(|| "joins".to_owned()))?;
    let words: &[&str] = match word.as_str() {
        "yes" if others.flag("all") => &["yes", "later"],
        word => &[word],
    };
    match there.set_up(words) {
        Ok(answer) => {
            if owed.is_some() {
                let _ = here.set_up(&["others", "told", &name]);
            }
            failed(&answer).map(|why| Heard::Failed(name, why))
        }
        Err(why) => Some(Heard::Failed(name, why)),
    }
}

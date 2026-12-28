//! One task that several agents were given (0.53), as the window has it: the
//! line over each of their chats, the card that holds what came of them
//! beside each other (`app/compare.rs`), and keeping the work of one. The
//! others are named with what they hold and asked about once; then they are
//! put away as any workspace is, out of the list with all of their files and
//! branches, and Clean Up proposes them. Undo brings them back.
use super::confirm::{Asked, Matter};
use super::tidying::Back;
use super::upkeep::{Look, away, unsent_words};
use super::*;
use crate::app::compare::{Compare, One, Outcome, Said, Spot, changed_words};
use crate::app::projects;
use crate::app::question::{Question, Tone, Words};
use crate::app::sidebar::State;
use crate::app::talk::once::Once;
use crate::app::text_field::visible;
use crate::app::tidy;
use crate::chat::js::J;
use crate::rows::Row;

/// How long a chat may take to tell what was said in it.
const TELLS: Duration = Duration::from_secs(90);
/// How often what they changed is counted anew while one of them works.
const AGAIN: Duration = Duration::from_secs(8);

/// What a computer answers of those that were given one task.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Told {
    all: Vec<Theirs>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Theirs {
    id: String,
    name: String,
    changed: Option<(u64, u64, u64)>,
}

impl Told {
    fn read(body: &str) -> Option<Told> {
        let told = J::parse(body)?;
        let count = |of: &J, key: &str| of.num(key).map(|n| n.max(0.) as u64);
        let one = |of: &J| {
            let changed = count(of, "added").zip(count(of, "removed")).zip(count(of, "files")).map(|((added, removed), files)| (added, removed, files));
            Some(Theirs { id: of.str("id")?.to_owned(), name: of.str("name").unwrap_or_default().to_owned(), changed })
        };
        Some(Told { all: told.get("workspaces")?.as_arr().iter().filter_map(one).collect() })
    }
}

/// What these names begin with alike, and how each goes on: "Login fix" of
/// "Login fix · Claude" and "Login fix · Codex". Where they were given other
/// names since, each stays whole.
fn told_apart(names: &[String]) -> (String, Vec<String>) {
    let split: Option<Vec<(&str, &str)>> = names.iter().map(|name| name.rsplit_once(" · ")).collect();
    match split {
        Some(split) if split.windows(2).all(|two| two[0].0 == two[1].0) && !split.is_empty() => (split[0].0.to_owned(), split.into_iter().map(|(_, who)| who.to_owned()).collect()),
        _ => ("Several Agents on One Task".to_owned(), names.to_vec()),
    }
}

/// The card, and what is still asked for it.
pub(super) struct Comparing {
    pub(super) card: Compare,
    route: Connection,
    /// The workspace it was opened from.
    id: String,
    counting: Option<mpsc::Receiver<Result<Told, String>>>,
    counted: Instant,
    /// By the place of each: what its chat is asked.
    asks: Vec<Option<Once>>,
}

/// One that is to be kept, asked about once.
pub(super) struct Keeping {
    pub(super) route: Connection,
    pub(super) id: String,
    look: Look<Told>,
}

/// What a computer was told to keep.
pub(super) struct Kept {
    route: Connection,
    id: String,
    /// What the one that stays is called; none where all of them stay.
    name: Option<String>,
    /// The others, as the person saw them named.
    named: Vec<String>,
    answer: mpsc::Receiver<Result<Vec<String>, String>>,
}

/// What the question says of one of the others.
fn holds(name: &str, changed: Option<(u64, u64, u64)>, state: State) -> (Tone, String) {
    let name = visible(name);
    let what = changed_words(changed);
    match state {
        State::Working => (Tone::Busy, format!("{name}: {what}. It is still working and goes on.")),
        State::Waiting => (Tone::Busy, format!("{name}: {what}. It asks you something.")),
        _ => (Tone::Plain, format!("{name}: {what}.")),
    }
}

const STAY: &str = "They leave the list with all of their files and branches. Nothing is deleted: Clean Up Workspaces… proposes them.";

impl Viewer {
    /// The conversation of a workspace: the agent's there that a person
    /// looks at first.
    fn talk_in(&self, route: &Connection, id: &str) -> Option<u32> {
        let bar = self.bar_at(route)?;
        bar.open_in(bar.projects.find(id)?).find(|&terminal| bar.agent_in(terminal).is_some())
    }

    fn state_in(&self, route: &Connection, id: &str) -> State {
        let Some((bar, ws)) = self.bar_at(route).and_then(|bar| Some((bar, bar.projects.find(id)?))) else { return State::Quiet };
        let states: Vec<State> = bar.open_in(ws).map(|terminal| bar.state(terminal)).collect();
        [State::Waiting, State::Working].into_iter().find(|state| states.contains(state)).unwrap_or(State::Quiet)
    }

    /// Compare, over the chat of `terminal`.
    pub(super) fn compare(&mut self, view: View, terminal: u32) {
        let route = self.connection.clone();
        let Some(bar) = &self.bar else { return };
        let ids = bar.abreast_of(terminal);
        let Some(id) = bar.workspace_of(terminal).map(|ws| ws.id.clone()).filter(|_| ids.len() > 1) else { return };
        let all: Vec<String> = ids.iter().map(|id| bar.projects.find(id).map(|ws| ws.name.clone()).unwrap_or_default()).collect();
        let (title, whos) = told_apart(&all);
        let ones: Vec<One> = ids.into_iter().zip(whos).map(|(id, who)| One { id, who, ..One::default() }).collect();
        self.set_aside();
        self.comparing = Some(Comparing { card: Compare::new(title, ones), route, id, counting: None, counted: Instant::now(), asks: Vec::new() });
        self.count_abreast(view);
        self.look_over_abreast(view);
        self.place();
        view.request_frame();
    }

    fn count_abreast(&mut self, view: View) {
        let Some(comparing) = &mut self.comparing else { return };
        comparing.counting = Some(told_by(view, &comparing.route, &comparing.id));
        comparing.counted = Instant::now();
    }

    /// Takes in who works and who has come to rest, and asks each chat what
    /// was said there: as the card opens, and again once a turn ended.
    fn look_over_abreast(&mut self, view: View) {
        let Some(mut comparing) = self.comparing.take() else { return };
        comparing.asks.resize_with(comparing.card.ones.len(), || None);
        for (n, one) in comparing.card.ones.iter_mut().enumerate() {
            let state = match self.state_in(&comparing.route, &one.id) {
                State::Working => "Working",
                State::Waiting => "Asks you",
                _ => "",
            };
            let rested = one.state == "Working" && state != "Working";
            one.state = state;
            one.terminal = self.talk_in(&comparing.route, &one.id);
            let bar = self.bar_at(&comparing.route);
            one.mark = one.terminal.and_then(|id| bar.map(|bar| bar.kind(id)));
            if one.said.is_some() && !rested || comparing.asks[n].is_some() {
                continue;
            }
            match one.terminal.and_then(|id| Some((id, bar?.asked_of(id)?))) {
                Some((id, follow)) => comparing.asks[n] = Some(Once::ask(view, &comparing.route, id, follow, J::obj().with("do", "brief"), TELLS)),
                None if one.said.is_none() => one.said = Some(Err("Its conversation is not open.".to_owned())),
                None => {}
            }
        }
        self.comparing = Some(comparing);
    }

    pub(super) fn tend_abreast(&mut self, view: View) {
        self.look_before_keeping(view);
        self.tend_choice(view);
        let Some(comparing) = &mut self.comparing else { return };
        if comparing.route.retired() || !self.connection.same(&comparing.route) {
            self.comparing = None;
            view.request_frame();
            return;
        }
        let now = Instant::now();
        for (ask, one) in comparing.asks.iter_mut().zip(&mut comparing.card.ones) {
            if let Some(said) = ask.as_mut().and_then(|ask| ask.over(now)) {
                *ask = None;
                // One in which nothing was said yet has no words, and one of
                // an earlier Moonship tells none.
                one.said = Some(match said {
                    Ok(told) => match told.get("last") {
                        Some(last) => {
                            let ran = last.str("ran").filter(|ran| !ran.is_empty()).map(|ran| (ran.to_owned(), last.flag("well")));
                            Ok(Said { answer: last.str("answer").unwrap_or_default().to_owned(), ran })
                        }
                        None => Err("Its chat tells this once it goes on with this Moonship.".to_owned()),
                    },
                    Err(why) if why == "Nothing was said in it yet." => Ok(Said::default()),
                    Err(why) => Err(why),
                });
                view.request_frame();
            }
        }
        if let Some(answer) = comparing.counting.as_ref().and_then(|counting| counting.try_recv().ok()) {
            comparing.counting = None;
            match answer {
                Ok(told) => {
                    comparing.card.failed = None;
                    for one in &mut comparing.card.ones {
                        one.changed = Some(told.all.iter().find(|theirs| theirs.id == one.id).and_then(|theirs| theirs.changed));
                    }
                }
                Err(why) => comparing.card.failed = Some(why),
            }
            view.request_frame();
        }
        let works = comparing.card.ones.iter().any(|one| one.state == "Working");
        let due = comparing.counting.is_none() && works;
        if due && now.duration_since(comparing.counted) >= AGAIN {
            self.count_abreast(view);
        } else if due {
            view.waker().wake_after(AGAIN + Duration::from_millis(10));
        }
        self.look_over_abreast(view);
    }

    pub(super) fn compare_input(&mut self, view: View, event: &Event) -> bool {
        let Some(comparing) = &mut self.comparing else { return false };
        match event {
            Event::Mouse(_) | Event::Key(_) | Event::Left => {}
            Event::Text(_) | Event::Marked { .. } | Event::Drop { .. } | Event::Paste(_) | Event::Scroll(_) => return true,
            Event::Command(number) => {
                self.comparing = None;
                view.request_frame();
                return Command::numbered(*number) == Some(Command::CloseTerminal);
            }
            _ => return false,
        }
        let outcome = comparing.card.input(event, self.size, self.glyphs.scale);
        view.request_frame();
        let Outcome::Do(spot) = outcome else { return true };
        let (route, from) = (comparing.route.clone(), comparing.id.clone());
        let one = |n: usize| comparing.card.ones.get(n).cloned();
        match spot {
            Spot::Close => self.comparing = None,
            Spot::Chat(n) => {
                if let Some(id) = one(n).and_then(|one| one.terminal) {
                    self.comparing = None;
                    self.look_at(view, id);
                }
            }
            Spot::Changes(n) => {
                let Some(one) = one(n) else { return true };
                self.comparing = None;
                match one.terminal {
                    Some(id) => self.look_at(view, id),
                    None => self.open_workspace_tab(view, one.id),
                }
                self.show_panel(view, sidebar::Panel::Changes);
            }
            // The question stands over the card, and Cancel leads back to it.
            Spot::Keep(n) => {
                if let Some(one) = one(n) {
                    self.ask_to_keep(view, &route, one.id);
                }
            }
            Spot::All => {
                self.comparing = None;
                self.choose_among(view, route, from, None, vec![]);
            }
        }
        true
    }

    /// Keep This One, over the chat of `terminal`.
    pub(super) fn keep_this_one(&mut self, view: View, terminal: u32) {
        let route = self.connection.clone();
        if let Some(id) = self.bar.as_ref().and_then(|bar| bar.workspace_of(terminal)).map(|ws| ws.id.clone()) {
            self.ask_to_keep(view, &route, id);
        }
    }

    fn ask_to_keep(&mut self, view: View, route: &Connection, id: String) {
        let Some(name) = self.bar_at(route).and_then(|bar| bar.projects.find(&id)).map(|ws| ws.name.clone()) else { return };
        let words = Words { card: "keep-one card", cancel: "cancel", accept: "keep" };
        let mut question = Question::new(words, format!("Keep “{}” and put the others away?", visible(&name)), vec![(Tone::Plain, "Looking at what the others hold…".into())], "Keep This One");
        question.waits = true;
        question.hesitate();
        if self.comparing.is_none() {
            self.set_aside();
        }
        self.ask(view, Matter::Keep(Keeping { route: route.clone(), id, look: Look::Wanted }), question);
        self.place();
        self.look_before_keeping(view);
    }

    fn look_before_keeping(&mut self, view: View) {
        let Some(Asked { matter: Matter::Keep(keeping), .. }) = &mut self.confirmation else { return };
        let (route, id) = (keeping.route.clone(), keeping.id.clone());
        let Some(answer) = keeping.look.answer(true, || told_by(view, &route, &id)) else { return };
        let (lines, waits) = match &answer {
            Ok(told) => {
                let others: Vec<&Theirs> = told.all.iter().filter(|one| one.id != id).collect();
                let mut lines: Vec<_> = others.iter().map(|one| holds(&one.name, one.changed, self.state_in(&route, &one.id))).collect();
                if let Some(bar) = self.bar_at(&route) {
                    let there: Vec<u32> = others.iter().filter_map(|one| bar.projects.find(&one.id)).flat_map(|ws| bar.open_in(ws)).collect();
                    lines.extend(unsent_words(bar, &self.talks.written(&route, bar, &there, |_| None), Some("stays there")));
                }
                lines.push((Tone::Plain, STAY.to_owned()));
                (lines, others.is_empty())
            }
            Err(why) => (vec![(Tone::Busy, why.clone())], true),
        };
        if let Some(Asked { question, .. }) = &mut self.confirmation {
            (question.lines, question.waits) = (lines, waits);
            question.hesitate();
        }
        view.request_frame();
    }

    /// The question answered: this one is kept.
    pub(super) fn keep_now(&mut self, view: View, keeping: Keeping) {
        self.comparing = None;
        let Some(bar) = self.bar_at(&keeping.route) else { return };
        let name = bar.projects.find(&keeping.id).map(|ws| ws.name.clone()).unwrap_or_default();
        let named = bar.abreast_with(&keeping.id).into_iter().filter(|id| *id != keeping.id).collect();
        self.choose_among(view, keeping.route, keeping.id, Some(name), named);
    }

    fn choose_among(&mut self, view: View, route: Connection, id: String, name: Option<String>, named: Vec<String>) {
        let (asks, choice, to) = (route.clone(), if name.is_some() { "keep" } else { "apart" }, id.clone());
        let answer = away(view, move || {
            let body = projects::request_known(&asks, &["abreast", &to, choice])?;
            let told = J::parse(&body).ok_or("What was kept could not be read. Look at the list.")?;
            Ok(told.arr("others").iter().filter_map(J::as_str).map(str::to_owned).collect())
        });
        self.kept_one.push(Kept { route, id, name, named, answer });
        view.request_frame();
    }

    /// Its computer has it: the others go out of the list, but for one that
    /// came to them since and was never named.
    fn tend_choice(&mut self, view: View) {
        let mut over = Vec::new();
        self.kept_one.retain_mut(|kept| match kept.answer.try_recv() {
            Err(mpsc::TryRecvError::Empty) => true,
            Err(mpsc::TryRecvError::Disconnected) => false,
            Ok(answer) => {
                over.push((kept.route.clone(), kept.id.clone(), kept.name.take(), std::mem::take(&mut kept.named), answer));
                false
            }
        });
        for (route, id, name, named, answer) in over {
            let others = match answer {
                Ok(others) => others,
                Err(why) => {
                    self.toast_failed(view, why);
                    continue;
                }
            };
            let rows: Vec<String> = others.into_iter().filter(|other| named.contains(other)).map(|other| Row::Workspace(other).word()).collect();
            let asks = |word: &str| rows.iter().map(|row| (route.clone(), vec![word.to_owned(), row.clone()])).collect::<Vec<_>>();
            if name.is_some() {
                self.tidying.awaits(tidy::send(asks("archive"), view.waker()));
            }
            let words = match &name {
                Some(name) => {
                    let count = if rows.len() == 1 { "The other is".to_owned() } else { format!("The {} others are", rows.len()) };
                    format!("Kept “{}”. {count} archived, nothing was deleted.", visible(name))
                }
                None => "All of them stay, each as work of its own.".to_owned(),
            };
            let back = if name.is_some() { asks("restore") } else { vec![] };
            self.tell_done(view, words, Back::Kept(route, id, back));
        }
    }

    /// Undo: nobody chose among them yet, and all are in the list.
    pub(super) fn keep_back(&mut self, view: View, route: Connection, id: String, asks: Vec<(Connection, Vec<String>)>) {
        self.tidying.awaits(tidy::send(asks, view.waker()));
        self.tidying.awaits(away(view, move || projects::request_known(&route, &["abreast", &id, "again"]).map(drop)));
    }

    pub(super) fn draw_compare(&self, over: &mut Vec<Mark<'_>>) {
        if let Some(comparing) = &self.comparing {
            comparing.card.draw(self.size, self.glyphs.scale, &self.theme, over);
        }
    }

    pub(super) fn describe_compare(&self) -> String {
        self.comparing.as_ref().map(|comparing| comparing.card.describe(self.size, self.glyphs.scale)).unwrap_or_default()
    }
}

fn told_by(view: View, route: &Connection, id: &str) -> mpsc::Receiver<Result<Told, String>> {
    let (route, id) = (route.clone(), id.to_owned());
    away(view, move || projects::request_known(&route, &["abreast", &id]).and_then(|body| Told::read(&body).ok_or_else(|| "What they changed could not be read.".to_owned())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn they_are_told_apart_by_who_they_are_and_by_their_whole_names_once_one_was_renamed() {
        let names = |all: &[&str]| all.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
        assert_eq!(told_apart(&names(&["Login · fix · Claude", "Login · fix · Codex"])), ("Login · fix".into(), names(&["Claude", "Codex"])));
        assert_eq!(told_apart(&names(&["Login fix · Claude", "Mine"])), ("Several Agents on One Task".into(), names(&["Login fix · Claude", "Mine"])));
    }

    #[test]
    fn what_a_computer_tells_is_read_also_where_it_cannot_count() {
        let told = Told::read(r#"{"version":1,"workspaces":[{"id":"a","name":"Fix · Claude","folder":"/w/a","branch":"ms/a","added":3,"removed":1,"files":2},{"id":"b","name":"Fix · Codex","folder":"/w/b","branch":"by-hand"}]}"#).unwrap();
        assert_eq!(told.all.iter().map(|one| one.changed).collect::<Vec<_>>(), [Some((3, 1, 2)), None]);
        assert_eq!(Told::read("{}"), None);
    }

    #[test]
    fn each_of_the_others_is_named_with_what_it_holds() {
        assert_eq!(holds("Fix · Codex", Some((3, 1, 2)), State::Quiet), (Tone::Plain, "Fix · Codex: 2 files · +3 −1.".into()));
        assert_eq!(holds("Fix · Pi", Some((0, 0, 0)), State::Working), (Tone::Busy, "Fix · Pi: Nothing changed. It is still working and goes on.".into()));
        assert_eq!(holds("Fix · Pi", None, State::Waiting), (Tone::Busy, "Fix · Pi: What it changed can’t be told here. It asks you something.".into()));
    }
}

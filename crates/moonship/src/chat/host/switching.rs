//! Another agent goes on in this chat (0.54), as a person asked for it:
//! `{"do":"agent","to":PROFILE}`. A chat's own agent ends, the head says who
//! goes on (`talk::switched`), and this program begins itself anew in place
//! with what that one finds in its environment. A conversation that goes on in
//! its agent's own program in a Terminal becomes a chat of the next one: this
//! computer's Core opens that where the Terminal is, and closes it once the
//! chat is there with all that was said.
use super::*;
use crate::chat::drive::Event;
use crate::chat::drive::open::Refusal;
use crate::chat::talk::{Next, UNDO};
use crate::projects::turning::ask;
use std::sync::mpsc::{Receiver, TryRecvError};

const LOOK: Duration = Duration::from_millis(40);
const AGAIN: Duration = Duration::from_secs(1);
/// How long the chat in the place of a Terminal may take to be there.
const COMES: Duration = Duration::from_secs(40);

#[derive(Default)]
pub(super) struct Switching {
    going: Option<Going>,
    /// The answer to the last press, by its key.
    came: Option<(String, String)>,
}

struct Going {
    key: String,
    client: Option<RawFd>,
    told: J,
    step: Step,
}

enum Step {
    /// The agent here is to be gone before this program begins anew.
    Ends { env: Vec<std::ffi::CString>, next: Instant },
    /// A chat is opened in the place of the Terminal.
    Opens(Receiver<Result<u32, String>>),
}

impl Switching {
    pub(super) fn busy(&self) -> bool {
        self.going.is_some()
    }

    pub(super) fn left(&mut self, fd: RawFd) {
        if let Some(going) = self.going.as_mut().filter(|going| going.client == Some(fd)) {
            going.client = None;
        }
    }

    pub(super) fn wake(&self) -> Option<Instant> {
        match &self.going.as_ref()?.step {
            Step::Ends { next, .. } => Some((*next).max(Instant::now() + LOOK)),
            Step::Opens(_) => Some(Instant::now() + LOOK),
        }
    }
}

/// Whom `value` names, and what its profile and `value` choose for it, with
/// what its environment adds.
fn next_of(to: &str, value: &J) -> Result<(Next, Vec<(String, String)>), String> {
    let (agent, slug) = to.split_once('@').map_or((to, None), |(agent, slug)| (agent, Some(slug)));
    let known = crate::agents::OFFERED.into_iter().find(|known| known.chat_name() == agent || known.name() == agent).ok_or_else(|| format!("There is no agent called {to} on this computer."))?;
    let chat = known.chat_name();
    if !crate::chat::agents().contains(&chat) {
        return Err(crate::chat::refused(chat));
    }
    let id = slug.map_or_else(|| known.name().to_owned(), |slug| format!("{}@{slug}", known.name()));
    let mut words = vec![slug.map_or_else(|| format!("chat:{chat}"), |slug| format!("chat:{chat}@{slug}"))];
    let said = |key: &str| value.str(key).filter(|word| !word.is_empty() && word.len() <= 200 && !word.chars().any(char::is_control));
    for key in ["model", "effort"] {
        words.extend(said(key).into_iter().flat_map(|word| [format!("--{key}"), word.to_owned()]));
    }
    let started = crate::profiles::read().start(&words, None, "")?;
    let (argv, env) = started.map_or((words, Vec::new()), |start| (start.argv, start.env));
    let mut chosen = J::obj();
    for pair in argv[1..].as_chunks::<2>().0 {
        if let Some(key) = pair[0].strip_prefix("--").filter(|key| matches!(*key, "model" | "effort")) {
            chosen.set(key, pair[1].as_str());
        }
    }
    if let Some(mode) = said("mode").filter(|mode| crate::models::mode_told(mode)) {
        chosen.set("mode", mode);
    }
    Ok((Next { agent: chat.to_owned(), name: crate::chat::title(chat).to_owned(), profile: id, chosen }, env))
}

/// This program's environment with that of the profile it goes on through, in
/// place of what the one before gave.
pub(in crate::chat) fn environment(folder: &str, given: &[(String, String)]) -> Vec<std::ffi::CString> {
    use crate::profiles::{ARGUMENTS, KEEP, PROGRAM, VARIABLE};
    use std::os::unix::ffi::OsStringExt;
    let before = std::env::var(KEEP).unwrap_or_default();
    let ours = |name: &str| [ARGUMENTS, KEEP, PROGRAM, VARIABLE].contains(&name) || before.split(',').any(|one| one == name);
    let (mut env, mut others) = (Vec::new(), Vec::new());
    for (name, value) in std::env::vars_os() {
        match (name.into_string(), value.into_string()) {
            (Ok(name), Ok(value)) => env.push((name, value)),
            (name, value) => {
                let bytes = |word: Result<String, std::ffi::OsString>| word.map_or_else(OsStringExt::into_vec, String::into_bytes);
                others.push([bytes(name), b"=".to_vec(), bytes(value)].concat());
            }
        }
    }
    env.retain(|(name, _)| !ours(name));
    crate::projects::variables::take_out(&mut env);
    crate::projects::variables::give(&mut env, folder, None, given);
    others.extend(env.into_iter().map(|(name, value)| format!("{name}={value}").into_bytes()));
    others.into_iter().filter_map(|pair| std::ffi::CString::new(pair).ok()).collect()
}

/// What a chat opened again is to have in its environment, where this program
/// was started without it: its agent changed since its Terminal was made.
pub(in crate::chat) fn environment_of(profile: &str, folder: &str) -> Option<Vec<std::ffi::CString>> {
    let (agent, _) = crate::profiles::named(profile)?;
    let now = std::env::var(crate::profiles::VARIABLE).unwrap_or_default();
    if now == profile || now.is_empty() && profile == agent.name() {
        return None;
    }
    let given = crate::profiles::read().gives(profile);
    // Nothing of it stands in this program's, and nothing is to.
    (!(now.is_empty() && given.is_empty())).then(|| environment(folder, &given))
}

/// When it is looked again for the profile this chat goes through.
#[derive(Default)]
pub(super) struct Account {
    next: Option<Instant>,
}

impl Account {
    /// Only while that is away, and somebody looks on.
    pub(super) fn wake(&self, clients: usize) -> Option<Instant> {
        self.next.filter(|_| clients > 0)
    }
}

/// How often that is.
const LOOKS: Duration = Duration::from_secs(2);

impl Host {
    /// Whether the profile this chat goes through is there: nothing goes while
    /// it is not, as that would be in another account. Once it is there again
    /// this program begins anew with what that gives it.
    pub(super) fn looks_at_its_account(&mut self, now: Instant) {
        if self.driver.follows() || self.switching.busy() || self.talk.leaves() {
            return;
        }
        let away = self.talk.head.str("agent").and_then(crate::chat::agent_of).and_then(crate::profiles::away);
        let back = self.talk.profile_away().filter(|_| away.is_none()).map(|was| crate::profiles::read().gives(&was.id));
        self.account.next = (away.is_some() || back.is_some()).then(|| now + LOOKS);
        match back {
            None => self.talk.profile_is(away),
            // A turn that runs goes on in the program that has it.
            Some(_) if self.talk.working() => {}
            Some(given) => {
                self.driver.rest();
                self.renewed(&environment(self.talk.folder(), &given), None);
            }
        }
    }

    /// The request to have another agent go on, or to undo that, if `value` is
    /// one: its answer now, or none where that comes later.
    pub(super) fn switching(&mut self, fd: RawFd, value: &J, who: &Who) -> Option<Option<String>> {
        let undo = value.str("do") == Some("act") && value.str("action") == Some(UNDO);
        if value.str("do") != Some("agent") && !undo {
            return None;
        }
        let key = value.str("key").unwrap_or_default();
        let refused = |why: Refusal| Some(Some(crate::chat::asked::line(key, Err(why))));
        if !crate::chat::talk::valid_key(key) {
            return refused(Refusal::new("A request needs a key: 1 to 96 letters, digits, dots, dashes or underscores."));
        }
        if let Some((_, answer)) = self.switching.came.as_ref().filter(|(known, _)| known == key) {
            return Some(Some(answer.clone()));
        }
        if let Some(going) = &mut self.switching.going {
            if going.key != key {
                return refused(Refusal::new("Another agent takes over already: a moment."));
            }
            going.client = Some(fd);
            return Some(None);
        }
        if who.inside {
            return refused(Refusal::new("A program in a Terminal cannot change who goes on here. Do it in a window or on a phone."));
        }
        let to = if undo { self.talk.undoes_agent(value.str("id").unwrap_or_default()) } else { value.str("to").map(str::to_owned) };
        let Some(to) = to else { return refused(Refusal::new(if undo { "There is nothing to undo: a message went since." } else { "Name the agent that goes on." })) };
        match self.sets_out_with(fd, key, &to, value) {
            Ok(()) => Some(None),
            Err((why, ends)) if ends.is_empty() => refused(Refusal::new(why)),
            Err((why, ends)) => {
                let ends = J::Arr(ends.into_iter().map(J::Str).collect());
                Some(Some(J::obj().with("re", key).with("error", why).with("ends", ends).text()))
            }
        }
    }

    fn sets_out_with(&mut self, fd: RawFd, key: &str, to: &str, value: &J) -> Result<(), (String, Vec<String>)> {
        let plain = |why: String| (why, Vec::new());
        if !self.talk.state().arr("can").iter().any(|can| can.as_str() == Some("agent")) {
            return Err(plain("Another agent cannot go on in this conversation.".into()));
        }
        self.talk.rests().map_err(|refusal| plain(refusal.why))?;
        if self.busy() || self.turning.busy() || self.carrying.busy() || self.crossing.busy() || self.going.is_some() || self.leaving_front.is_some() || self.reading.is_some() || self.holding.is_some() || self.talk.leaves() {
            return Err(plain("It changes now: a moment.".into()));
        }
        if self.talk.on_its_way() {
            return Err(plain(crate::chat::talk::KEEPING.into()));
        }
        if self.front.is_some() {
            return Err(plain("It goes on in the Terminal now: bring the chat back first.".into()));
        }
        let (next, env) = next_of(to, value).map_err(plain)?;
        let follows = self.driver.follows();
        let agent = crate::agents::OFFERED.into_iter().find(|agent| Some(agent.chat_name()) == self.talk.head.str("agent"));
        let own = if follows { self.driver.profile() } else { agent.map(|agent| crate::profiles::told(agent).profile) }.filter(|own| !own.is_empty());
        let own = own.or_else(|| agent.map(|agent| agent.name().to_owned())).unwrap_or_default();
        if own == next.profile {
            return Err(plain(format!("{} goes on here already.", next.name)));
        }
        if self.talk.head.str("agent") == Some(&next.agent) && self.talk.can_carry() {
            return Err(plain(format!("That is another account of {}: use “Continue as” in the menu for it.", next.name)));
        }
        let ends = self.talk.left_behind();
        if !ends.is_empty() && !value.flag("ends") {
            return Err((format!("This would end: {}.", ends.join(", ")), ends));
        }
        let told = J::obj().with("agent", next.agent.as_str()).with("name", next.name.as_str());
        let step = if follows { self.in_its_place(&next, &own).map_err(plain)? } else {
            self.talk.goes_on_with(&next, &own);
            self.talk.leave();
            self.driver.rest();
            if let Some(terminal) = held::terminal() {
                let profile = if env.is_empty() { String::new() } else { next.profile.clone() };
                let _ = std::thread::Builder::new().name("chat-agent".into()).spawn(move || drop(ask(&["agent-now", &terminal.to_string(), &profile])));
            }
            Step::Ends { env: environment(self.talk.folder(), &env), next: Instant::now() }
        };
        self.switching.going = Some(Going { key: key.to_owned(), client: Some(fd), told, step });
        Ok(())
    }

    /// A chat of `next` where the Terminal is, with all that was said there.
    fn in_its_place(&mut self, next: &Next, own: &str) -> Result<Step, String> {
        let (waits, along) = self.talk.written();
        if !waits.is_empty() {
            return Err("Send or take out the messages that wait first.".into());
        }
        let terminal = self.path.file_stem().and_then(|name| name.to_str()?.parse().ok()).or_else(held::terminal).ok_or("This conversation is in no Terminal.")?;
        let mut words = vec![if next.profile.contains('@') { format!("chat:{}@{}", next.agent, next.profile.split_once('@').map_or("", |(_, slug)| slug)) } else { format!("chat:{}", next.agent) }];
        for key in ["model", "effort", "mode"] {
            words.extend(next.chosen.str(key).into_iter().flat_map(|word| [format!("--{key}"), word.to_owned()]));
        }
        self.talk.is_had_through(own);
        // Nothing said yet is nothing to take along.
        let last = self.talk.recent(usize::MAX).into_iter().rev().find(|item| item.str("kind") == Some("turn") && item.get("end").is_some() && item.get("in").is_none());
        if let Some(last) = last.as_ref().and_then(|turn| turn.str("id")) {
            words.extend(["--from", &self.talk.chat, "--at", last, "--as", crate::chat::copy::HERE].map(str::to_owned));
            words.extend(along.draft.as_ref().and_then(|draft| draft.str("text")).into_iter().flat_map(|draft| ["--draft".to_owned(), draft.to_owned()]));
        }
        let folder = self.talk.folder().to_owned();
        let (tell, told) = std::sync::mpsc::channel();
        let _ = std::thread::Builder::new().name("chat-agent".into()).spawn(move || tell.send(opens_there(terminal, &folder, &words)));
        Ok(Step::Opens(told))
    }

    /// The next step of one under way. Looked at from the loop.
    pub(super) fn switches(&mut self, now: Instant) {
        let Some(going) = &mut self.switching.going else { return };
        match &mut going.step {
            Step::Ends { env, next } => {
                if now < *next || crate::chat::drive::process::leaving() {
                    return;
                }
                *next = now + AGAIN;
                let env = env.clone();
                let line = crate::chat::asked::line(&going.key, Ok(going.told.clone()));
                let client = going.client.take();
                self.settle();
                self.answers(client, &line);
                self.renewed(&env, Some("--moved"));
            }
            Step::Opens(told) => {
                let opened = match told.try_recv() {
                    Err(TryRecvError::Empty) => return,
                    Ok(opened) => opened,
                    Err(TryRecvError::Disconnected) => Err(crate::projects::CHECK.to_owned()),
                };
                let Some(Going { key, client, told, .. }) = self.switching.going.take() else { return };
                if let (Err(why), None) = (&opened, client) {
                    let id = format!("agent-{}", &crate::chat::journal_id()[..8]);
                    self.talk.apply(Event::Set(J::obj().with("id", id).with("kind", "note").with("tone", "warn").with("text", why.as_str())), self.driver.as_mut());
                }
                let line = crate::chat::asked::line(&key, opened.map(|terminal| told.with("terminal", f64::from(terminal))).map_err(Refusal::new));
                self.switching.came = Some((key, line.clone()));
                self.settle();
                self.answers(client, &line);
            }
        }
    }
}

/// Has the Core open `words` where Terminal `terminal` is, waits until that
/// chat is there, and has the Terminal closed: else the chat, and all is as it
/// was.
fn opens_there(terminal: u32, folder: &str, words: &[String]) -> Result<u32, String> {
    let old = terminal.to_string();
    let mut asks = vec!["agent-there", old.as_str(), folder];
    asks.extend(words.iter().map(String::as_str));
    let new = ask(&asks).map_err(|why| if why == crate::projects::UNKNOWN { crate::who::OLDER.to_owned() } else { why })?;
    let new: u32 = new.trim().parse().map_err(|_| crate::projects::CHECK.to_owned())?;
    let until = Instant::now() + COMES;
    let there = loop {
        // It serves nobody before it has taken in what was said.
        if crate::chat::reach_running(new).is_some_and(crate::chat::tells) {
            break true;
        }
        if Instant::now() >= until {
            break false;
        }
        std::thread::sleep(Duration::from_millis(150));
    };
    let gone = new.to_string();
    if !there {
        let _ = ask(&["agent-over", &gone, ""]);
        return Err("The chat did not begin. Nothing was changed.".into());
    }
    ask(&["agent-over", &old, &gone])?;
    Ok(new)
}

//! A conversation without a project, as whoever turns it into one finds it:
//! where its agent works, what it made, what would end with its program. A
//! chat's own program tells it, and that which follows the one in a Terminal.
use super::*;
use crate::agents::Agent;
use crate::chat::Reading;
use std::time::Instant;

/// How long a chat's program may take for all of it: the agent begins there
/// first, which may be slow on a busy computer.
const GOES: Duration = Duration::from_secs(55);

/// The agents that go on in another folder with the whole of a conversation:
/// the others begin a new one there, with a summary.
const WHOLE: [&str; 3] = ["claude", "codex", "pi"];

/// One of them.
pub(super) struct Talks {
    /// None where nobody but its agent's own program can read it.
    there: Option<Reading>,
    pub agent: String,
    pub name: String,
    /// The folder its agent's program is in, and the one it works in now, as
    /// it tells it: it may have gone on from there by itself.
    pub root: String,
    pub now: String,
}

/// A folder by its real path, as the list has it.
fn real(folder: &str) -> String {
    super::super::asked::real(folder).unwrap_or_else(|| folder.to_owned())
}

/// Whether the person or the agent said something in it.
fn said(items: &[J]) -> bool {
    items.iter().any(|item| item.str("kind") == Some("user") && item.str("state") != Some("waiting"))
}

impl Talks {
    pub fn of(stands: &Stands) -> Result<Self, String> {
        let word = |key: &str| stands.told.str(key).unwrap_or_default().to_owned();
        let chat = stands.kind == Kind::Chat;
        let there = match Reading::at(stands.terminal()) {
            Ok(there) => Some(there),
            Err(why) if chat => return Err(why),
            Err(_) => None,
        };
        let hello = there.as_ref().map(Reading::hello).cloned().unwrap_or_default();
        let agent = if chat { hello.str("agent").unwrap_or_default().to_owned() } else { word("agent") };
        let name = hello.str("name").filter(|name| !name.is_empty()).map(str::to_owned).or_else(|| Agent::offered(&agent).map(|agent| agent.title().to_owned()));
        let session = if chat { crate::chat::journal::session(&word("chat")).map(|(_, session)| session).unwrap_or_default() } else { word("session") };
        // A server has the conversations of the others: its program's own
        // folder is not theirs.
        let own = hello.str("folder").filter(|folder| folder.starts_with('/') && (chat || matches!(agent.as_str(), "codex" | "antigravity")));
        let root = own.map_or_else(|| stands.folder(), real);
        let tells = (agent == "claude").then(|| crate::chat::record_there(stands.told.num("pid").unwrap_or_default() as i32, &session)).flatten();
        let now = tells.and_then(|record| crate::conversations::claude::works_in(&record, &root)).map(|folder| real(&folder)).filter(|folder| Path::new(folder).is_dir());
        Ok(Self { there, name: name.unwrap_or_else(|| agent.clone()), agent, now: now.unwrap_or_else(|| root.clone()), root })
    }

    pub fn items(&self) -> &[J] {
        self.there.as_ref().map_or(&[], |there| &there.items)
    }

    fn state(&self) -> J {
        self.there.as_ref().map(Reading::state).cloned().unwrap_or_default()
    }

    /// Whether Moonship can read what was said in it.
    pub fn read(&self) -> bool {
        self.there.is_some()
    }

    /// Why it cannot go now, in a few words.
    pub fn waits(&self, stands: &Stands) -> String {
        let told = stands.told.str("waits").unwrap_or_default();
        if told.is_empty() { waits(&self.state(), self.items().iter().any(helps)).to_owned() } else { told.to_owned() }
    }

    /// How it goes on in another folder than its own.
    pub fn goes(&self) -> Goes {
        if WHOLE.contains(&self.agent.as_str()) || self.read() && !said(self.items()) { Goes::Whole } else { Goes::Summary }
    }

    /// Whether it can go on in another folder than its own at all; else why
    /// not.
    pub fn can_go(&self, stands: &Stands) -> Result<(), String> {
        if stands.kind == Kind::Chat {
            return Ok(());
        }
        // Its own command takes it there, with whatever it has.
        if self.agent == "claude" {
            return if stands.told.flag("talks") || stands.told.get("asleep").is_some() { Ok(()) } else { Err(crate::asleep::NOTHING_SAID.into()) };
        }
        match stands.told.str("bound") {
            Some(why) => Err(crate::asleep::why_awake(why).to_owned()),
            None if !self.read() => Err(format!("Moonship cannot read what was said to {}, so it goes on in no other folder than the one it works in.", self.name)),
            None => Ok(()),
        }
    }

    /// What its own program says to the press `key`, where that is what it is
    /// on its way by, or asks something first.
    pub fn on_its_way(&mut self, key: &str) -> Option<Result<J, String>> {
        let state = self.state();
        let by = state.get("turning").and_then(|turning| turning.str("key")) == Some(key);
        if by { self.asks("turn", key, None).or_else(|| Some(Err(super::super::CHECK.into()))) } else { None }
    }

    /// The commands that end with its agent's program: the agent's own that go
    /// on in the background, by their words.
    pub fn ends(&self) -> Vec<String> {
        let goes_on = |item: &&J| item.str("kind") == Some("step") && item.str("verb") == Some("run") && item.flag("background") && item.str("state") == Some("doing");
        let words = |item: &J| item.str("short").or_else(|| item.str("what")).map(|what| what.lines().next().unwrap_or_default().to_owned());
        self.items().iter().filter(goes_on).filter_map(words).filter(|words| !words.is_empty()).collect()
    }

    /// Whether its agent's own program has the Terminal, with a prompt that
    /// words may stand at.
    fn prompts(&self, stands: &Stands) -> bool {
        stands.kind == Kind::Agent && stands.told.get("asleep").is_none() || self.state().str("form") == Some("terminal")
    }

    /// What that shows there, and whose it is.
    fn shows(&self, stands: &Stands) -> Option<(vt::Screen, Agent)> {
        let agent = Agent::offered(&self.agent).or_else(|| (self.agent == "antigravity").then_some(Agent::Antigravity))?;
        Some((crate::screen_of(&stands.terminal().to_string()).ok()?, agent))
    }

    /// The words that stand unsent in the prompt of its agent's own program, as
    /// that tells them, else as its Terminal shows them.
    pub fn prompt(&self, stands: &Stands) -> String {
        let shown = || self.shows(stands).filter(|_| self.prompts(stands)).map(|(screen, agent)| crate::chat::field_words(&screen, agent));
        self.state().get("unsent").and_then(|unsent| unsent.str("text")).map(str::to_owned).or_else(shown).unwrap_or_default()
    }

    /// Whether nobody can see if words stand there, as while a list lies over
    /// it, and that program ends as it goes on in another folder: only Claude
    /// Code's own does not, in a Terminal.
    pub fn unseen(&self, stands: &Stands) -> bool {
        let ends = self.prompts(stands) && (stands.kind == Kind::Chat || self.agent != "claude");
        ends && self.state().get("unsent").is_none() && self.shows(stands).is_none_or(|(screen, agent)| crate::chat::field_there(&screen, agent).typed.is_none())
    }

    /// Why a chat that shows its agent's own program does not have that end:
    /// what stands at its prompt would be lost. Others are kept from that where
    /// they type, or are put to sleep.
    pub fn has_said(&self, stands: &Stands) -> Result<(), String> {
        let in_the_way = stands.kind == Kind::Chat && self.state().str("form") == Some("terminal") && !self.prompt(stands).is_empty();
        if in_the_way { Err("There is unsent text in the Terminal's own prompt.".into()) } else { Ok(()) }
    }

    /// What it has of its own that could be its project, the one to be chosen
    /// first the first: where its agent works now, or of a folder that it made
    /// the very one that is around that; then what else it made.
    pub fn own(&self, places: &Places) -> Vec<Own> {
        let made = self.made(places);
        let around = made.iter().find(|made| Path::new(&self.now).starts_with(made)).cloned();
        let works = works(places, around.as_deref().unwrap_or(&self.now), Goes::Stays).map(|own| Own { goes: self.goes_in(&own.folder), ..own });
        let is_there = |folder: &String| works.as_ref().is_some_and(|own| own.folder == *folder);
        let others: Vec<Own> = made.iter().filter(|folder| !is_there(folder)).map(|folder| Own { folder: folder.clone(), how: How::Made, git: checkout::describe(folder).is_some(), goes: self.goes_in(folder) }).collect();
        works.into_iter().chain(others).collect()
    }

    /// The folders that it made, the one it worked in last first.
    pub fn made(&self, places: &Places) -> Vec<String> {
        made::look(self.items(), &self.root, None, places).folders
    }

    /// The files that it made right in `folder`, where that has files of all
    /// kinds.
    pub fn loose(&self, folder: &str, places: &Places) -> Vec<String> {
        made::look(self.items(), folder, None, places).loose
    }

    /// How it goes on in `folder`: with its agent as it is where that is in it.
    fn goes_in(&self, folder: &str) -> Goes {
        if Path::new(&self.root).starts_with(folder) { Goes::Stays } else { self.goes() }
    }

    /// `turn-look` of one.
    pub fn look(&self, stands: &Stands, places: &Places) -> Look {
        let own = self.own(places);
        let waits = match self.waits(stands) {
            // It has nowhere to go to.
            waits if waits.is_empty() && own.is_empty() => self.can_go(stands).err().map(|why| why.trim_end_matches('.').to_owned()).unwrap_or_default(),
            waits => waits,
        };
        Look { waits, shell: false, agent: self.name.clone(), now: self.now.clone(), own, project: None, within: None, loose: self.loose(&self.now, places), ends: self.ends(), goes: self.goes(), prompt: self.prompt(stands), unseen: self.unseen(stands) }
    }

    /// What it is called: a new branch for it is named by that.
    pub fn title(&self, stands: &Stands) -> String {
        let named = stands.told.str("title").map(str::to_owned).filter(|title| !title.is_empty());
        let first = || self.items().iter().find(|item| item.str("kind") == Some("user")).and_then(|item| item.str("text")).map(str::to_owned);
        named.or_else(first).filter(|words| !words.trim().is_empty()).unwrap_or_else(|| self.name.clone())
    }

    /// Asks its own program to carry `plan` out: what became of it. None where
    /// it did not answer, so that nobody knows.
    pub fn asks(&mut self, what: &str, key: &str, plan: Option<J>) -> Option<Result<J, String>> {
        let request = J::obj().with("do", what);
        let request = if let Some(plan) = plan { request.with("plan", plan) } else { request };
        self.there.as_mut()?.ask(request, key, Instant::now() + GOES)
    }
}

/// Whether `item` is a sub-agent at work, by the one rule there is for every
/// agent.
fn helps(item: &J) -> bool {
    item.str("kind") == Some("step") && item.str("verb") == Some("agent") && item.flag("background") && item.str("state") == Some("doing") && item.get("in").is_none()
}

/// Why it cannot go while its agent begins.
pub(crate) const STARTING: &str = "Its agent is starting";

/// Why a conversation cannot go to another folder now, by the `state` that its
/// program tells of it, and whether a sub-agent of it is at work (`helped`);
/// empty where nothing keeps it.
pub(crate) fn waits(state: &J, helped: bool) -> &'static str {
    let phase = state.str("phase").unwrap_or_default();
    let asks = !state.arr("asks").is_empty() || phase == "asking";
    let works = helped || matches!(phase, "working" | "compacting" | "stopping") || state.num("background").is_some_and(|agents| agents > 0.0) || state.get("setup").is_some_and(|setup| setup.get("doing").is_some());
    if asks {
        "It asks you something"
    } else if phase == "starting" || state.flag("begins") {
        STARTING
    } else if works {
        "Its agent is at work"
    } else if state.get("goOn").is_some() {
        "It goes on by itself later"
    } else {
        ""
    }
}

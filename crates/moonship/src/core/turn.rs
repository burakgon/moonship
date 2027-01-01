//! What has no project goes to one (0.50): a conversation, as a chat or in its
//! agent's own program, or a shell with the folder it stands in. Whoever asks
//! has the agent take it up there first (`projects::turning`, a chat's own
//! program for a chat); only then this computer's list is another, here, all
//! at once. And here is kept what the way back needs, for as long as nothing
//! was sent there and nothing else was begun: which comes first is decided on
//! this one loop.
use super::sleep::Again;
use super::*;
use crate::asleep;
use crate::chat::js::J;
use crate::conversations::moved;
use crate::projects::turn::{Listed, Made, Moved, NO_WAY_BACK};
use crate::projects::Without;
use restore::waits::Kept;

/// How a chat is told that there is no way back any more, by its socket.
const TOLD: Duration = Duration::from_secs(2);

/// What a move made on the disk, which goes again with it where nothing was
/// put into it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum New {
    #[default]
    Nothing,
    Folder,
    Branch,
}

impl New {
    fn word(self) -> &'static str {
        match self {
            New::Nothing => "",
            New::Folder => "folder",
            New::Branch => "branch",
        }
    }

    fn read(word: &str) -> Self {
        [New::Folder, New::Branch].into_iter().find(|new| new.word() == word).unwrap_or_default()
    }
}

/// One that went, as it can be taken back.
#[derive(Clone, Debug, Default, PartialEq)]
struct Went {
    /// The Terminal of the conversation, and the key it was asked with.
    terminal: u32,
    key: String,
    moved: Moved,
    /// The row it is in now, and whether that came with it.
    row: String,
    new_row: bool,
    new: New,
    /// Those that went, itself first, each with the row it was in, and what
    /// stood there without a project.
    was: Vec<(u32, String)>,
    without: Vec<Without>,
    /// A chat tells of the way back itself.
    chat: bool,
    /// When it went, in seconds; and that its agent begins there with words
    /// that are Moonship's, not the person's.
    at: u64,
    begins: bool,
    /// By what its agent's own program is woken where it was, for one that was
    /// begun again there.
    again: Option<Again>,
    /// The conversation, where its agent's own program has it and another
    /// folder than before.
    talk: Option<Talked>,
}

/// A conversation as its agent names it: before it went, and there. That is
/// empty while it has no name there yet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Talked {
    agent: String,
    before: String,
    now: String,
}

impl Talked {
    fn json(&self) -> J {
        J::obj().with("agent", self.agent.as_str()).with("before", self.before.as_str()).with("now", self.now.as_str())
    }

    fn read(told: &J) -> Option<Self> {
        let word = |key: &str| told.str(key).map(str::to_owned);
        Some(Self { agent: word("agent")?, before: word("before")?, now: word("now")? })
    }

    /// What the list of old conversations is to have of it, in `folder`, since
    /// it was in `from` until now.
    fn listed(&self, folder: &str, from: &str) -> moved::Moved {
        let of = Some(&self.before).filter(|before| **before != self.now).cloned();
        let stood = Some((from.to_owned(), crate::chat::js::now_ms() as u64)).filter(|(from, _)| !from.is_empty());
        moved::Moved { agent: self.agent.clone(), id: self.now.clone(), of: of.into_iter().collect(), folder: folder.to_owned(), chat: String::new(), stood }
    }
}

/// What the agent in a Terminal made in the conversation `of`: the folder it
/// worked in last first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct There {
    of: String,
    folders: Vec<Made>,
}

impl There {
    fn json(&self) -> J {
        J::obj().with("of", self.of.as_str()).with("folders", J::Arr(self.folders.iter().map(Made::json).collect()))
    }

    fn read(told: &J) -> Self {
        Self { of: told.str("of").unwrap_or_default().to_owned(), folders: told.arr("folders").iter().filter_map(Made::read).take(FOLDERS).collect() }
    }
}

/// One on its way by its agent's own program in its Terminal, until that is
/// seen to be there: whoever asked for it may be gone by then.
#[derive(Clone, Debug, Default)]
struct Way {
    key: String,
    /// What the list is told once it is there, as for `turn-moves`; nothing
    /// where it comes back.
    plan: Option<J>,
    /// It was put to sleep, and is woken there: by what, and by what it is
    /// where it was. Else its program was told to go, and asks something first.
    wakes: Option<(Again, Again)>,
    talk: Option<Talked>,
    /// Since when a program that asked something is at its prompt again without
    /// being there, or ended.
    over: Option<Instant>,
    /// Why it is where it was after all.
    failed: Option<String>,
}

impl Way {
    fn json(&self) -> J {
        let told = J::obj().with("key", self.key.as_str()).with("plan", self.plan.clone().unwrap_or_default()).with("talk", self.talk.as_ref().map(Talked::json).unwrap_or_default());
        match &self.wakes {
            Some((there, again)) => told.with("there", there.json()).with("again", again.json()),
            None => told,
        }
    }

    fn read(told: &J) -> Option<Self> {
        let again = |key: &str| told.get(key).and_then(Again::read);
        Some(Self { key: told.str("key")?.to_owned(), plan: told.get("plan").filter(|plan| plan.get("folder").is_some()).cloned(), wakes: again("there").zip(again("again")), talk: told.get("talk").and_then(Talked::read), ..Self::default() })
    }
}

impl Went {
    /// The others that came along, without their Helpers.
    fn with(&self, layout: &Layout) -> Vec<u32> {
        self.was.iter().map(|(id, _)| *id).filter(|id| *id != self.terminal && layout.opener(*id).is_none()).collect()
    }

    fn json(&self) -> J {
        let was = self.was.iter().map(|(id, row)| J::obj().with("terminal", f64::from(*id)).with("row", row.as_str())).collect();
        let without = self.without.iter().map(|one| J::obj().with("id", one.id.as_str()).with("folder", one.folder.as_str()).with("title", one.title.as_str())).collect();
        J::obj()
            .with("terminal", f64::from(self.terminal))
            .with("key", self.key.as_str())
            .with("moved", self.moved.json())
            .with("row", self.row.as_str())
            .with("newRow", self.new_row)
            .with("new", self.new.word())
            .with("was", J::Arr(was))
            .with("without", J::Arr(without))
            .with("chat", self.chat)
            .with("at", self.at)
            .with("begins", self.begins)
            .with("again", self.again.as_ref().map(Again::json).unwrap_or_default())
            .with("talk", self.talk.as_ref().map(Talked::json).unwrap_or_default())
    }

    fn read(told: &J) -> Option<Self> {
        let word = |one: &J, key: &str| one.str(key).map(str::to_owned);
        let was: Vec<(u32, String)> = told.arr("was").iter().filter_map(|one| Some((one.num("terminal")? as u32, word(one, "row")?))).collect();
        Some(Self {
            terminal: told.num("terminal")? as u32,
            key: word(told, "key")?,
            moved: Moved::read(told.get("moved")?)?,
            row: word(told, "row")?,
            new_row: told.flag("newRow"),
            new: New::read(told.str("new").unwrap_or_default()),
            was,
            without: told.arr("without").iter().filter_map(|one| Some(Without { id: word(one, "id")?, folder: word(one, "folder")?, title: word(one, "title")? })).collect(),
            chat: told.flag("chat"),
            at: told.num("at").unwrap_or_default() as u64,
            begins: told.flag("begins"),
            again: told.get("again").and_then(Again::read),
            talk: told.get("talk").and_then(Talked::read),
        })
    }
}

/// What the Core keeps of it, in a file beside the list of projects.
#[derive(Default)]
pub(super) struct Turns {
    /// The file of what comes back after a restart, which this one is beside.
    beside: Option<PathBuf>,
    went: Vec<Went>,
    /// What the agents in Terminals made without a project.
    made: BTreeMap<u32, There>,
    /// The conversations that began anew where they went, until their agent
    /// has a name for them.
    unnamed: BTreeMap<u32, moved::Moved>,
    /// Since which second the agents at work in Terminals are.
    works: BTreeMap<u32, u64>,
    /// Those on their way, each with who asked and by which key.
    going: BTreeMap<u32, (RawFd, String)>,
    ways: BTreeMap<u32, Way>,
    /// The Terminals of those that are looked at in a moment.
    looks: BTreeSet<u32>,
    /// Those whose person was told that nobody can see whether something stands
    /// unsent at the prompt, with how often something was typed there by then.
    warned: BTreeMap<u32, u64>,
    /// What the file holds.
    kept: Vec<u8>,
    /// The system did not hand it out: it is asked for again before anything
    /// takes its place.
    unread: bool,
}

/// Whether the file that `told` this is of the Keeper `owner`.
fn of(told: &J, owner: restore::Owner) -> bool {
    (told.num("keeper"), told.num("since")) == (Some(f64::from(owner.0)), Some(owner.1 as f64))
}

impl Turns {
    /// As the Core before left it: `ids` are the Terminals there are, where the
    /// file is of the Keeper this one runs under.
    fn load(beside: Option<PathBuf>, owner: restore::Owner, ids: &[u32]) -> Self {
        let mut turns = Self { beside, ..Self::default() };
        turns.take_in(owner, |id| ids.contains(&id));
        turns
    }

    /// Takes in what the file has of the Terminals there `are`, of which nothing
    /// else is known by now.
    fn take_in(&mut self, owner: restore::Owner, are: impl Fn(u32) -> bool) {
        let Some(path) = self.beside.as_deref().map(|restore| Kept::Turned.beside(restore)) else { return };
        let kept = match crate::projects::read_private(&path, MOST) {
            Ok(kept) => kept.unwrap_or_default(),
            Err(_) => return self.unread = true,
        };
        self.unread = false;
        let Some(told) = std::str::from_utf8(&kept).ok().and_then(J::parse) else { return };
        let ways = told.arr("ways").iter().filter_map(|one| Some((one.num("terminal")? as u32, Way::read(one)?)));
        if !of(&told, owner) {
            // Those of a Keeper before wait for their Terminals; what was on its
            // way is brought back where it was.
            return ways.filter_map(|(_, way)| way.plan).for_each(crate::projects::turning::unmakes);
        }
        for (id, way) in ways.filter(|(id, _)| are(*id)) {
            self.ways.entry(id).or_insert(way);
        }
        for went in told.arr("went").iter().filter_map(Went::read).filter(|went| are(went.terminal)) {
            if !self.went.iter().any(|one| one.terminal == went.terminal) {
                self.went.push(went);
            }
        }
        for (id, one) in told.arr("made").iter().filter_map(|one| Some((one.num("terminal")? as u32, one))).filter(|(id, _)| are(*id)) {
            self.made.entry(id).or_insert_with(|| There::read(one));
        }
        for (id, one) in told.arr("unnamed").iter().filter_map(|one| Some((one.num("terminal")? as u32, moved::Moved::read(one)?))).filter(|(id, _)| are(*id)) {
            self.unnamed.entry(id).or_insert(one);
        }
        self.kept = kept;
    }

    /// The Terminals of the Keeper `owner` before are back, by the numbers they
    /// have now: so is what its file at `path` tells of them.
    fn brought_back(&mut self, owner: restore::Owner, path: &Path, opened: &BTreeMap<u32, u32>) {
        let kept = crate::projects::read_private(path, MOST).ok().flatten().unwrap_or_default();
        let Some(told) = std::str::from_utf8(&kept).ok().and_then(J::parse).filter(|told| of(told, owner)) else { return };
        for mut one in told.arr("went").iter().filter_map(Went::read) {
            let Some(terminal) = opened.get(&one.terminal).filter(|id| !self.went.iter().any(|went| went.terminal == **id)) else { continue };
            one.terminal = *terminal;
            one.was = one.was.into_iter().filter_map(|(id, row)| Some((*opened.get(&id)?, row))).collect();
            self.went.push(one);
        }
        let made = told.arr("made").iter().filter_map(|one| Some((*opened.get(&(one.num("terminal")? as u32))?, There::read(one))));
        self.made.extend(made);
    }

    fn keep(&mut self, owner: restore::Owner) {
        if self.unread {
            self.take_in(owner, |_| true);
        }
        let Some(restore) = self.beside.as_ref().filter(|_| !self.unread) else { return };
        let went = self.went.iter().map(Went::json).collect();
        let made = self.made.iter().map(|(id, made)| made.json().with("terminal", f64::from(*id))).collect();
        let unnamed: Vec<J> = self.unnamed.iter().map(|(id, one)| one.json().with("terminal", f64::from(*id))).collect();
        let ways: Vec<J> = self.ways.iter().filter(|(_, way)| way.failed.is_none()).map(|(id, way)| way.json().with("terminal", f64::from(*id))).collect();
        let nothing = self.went.is_empty() && self.made.is_empty() && ways.is_empty() && unnamed.is_empty();
        let told = || J::obj().with("version", 1u64).with("keeper", f64::from(owner.0)).with("since", owner.1).with("went", J::Arr(went)).with("made", J::Arr(made)).with("ways", J::Arr(ways)).with("unnamed", J::Arr(unnamed));
        let bytes = if nothing { Vec::new() } else { told().text().into_bytes() };
        if bytes == self.kept {
            return;
        }
        // Those of a Keeper before wait with their Terminals.
        let path = Kept::Turned.beside(restore);
        let kept = match nothing {
            true => restore::waits::make_way(restore, owner).and_then(|()| std::fs::remove_file(path).or_else(|e| if e.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(e) })),
            false => restore::waits::write(restore, owner, &path, &bytes),
        };
        match kept {
            Ok(()) => self.kept = bytes,
            Err(e) => eprintln!("moonship: what went to a project is not kept: {e}"),
        }
    }

    fn of(&self, id: u32) -> Option<&Went> {
        self.went.iter().find(|went| went.terminal == id)
    }

    /// Whoever asked is gone: what it began goes no further.
    pub(super) fn client_gone(&mut self, client: RawFd) {
        self.going.retain(|_, (by, _)| *by != client);
    }
}

/// The most the file has.
pub(super) const MOST: usize = 1 << 20;
/// How long a program is at its prompt again before it is taken to stay where
/// it is: it says that it went only after its question is gone.
const STAYS: Duration = Duration::from_secs(1);
/// The timers that look after them: one for each Terminal, by its id.
pub(super) const TIMER: usize = 1 << 43;
/// When it is looked whether one is there, after something was printed: what a
/// program draws comes in pieces.
const DRAWN: Duration = Duration::from_millis(100);
/// How many folders are kept of one Terminal.
const FOLDERS: usize = 8;

const THERE: &str = "It works there already.";
const ON_ITS_WAY: &str = "It is on its way to a project already.";
const NOT_YOURS: &str = "A program can do this for its own Terminal alone.";

/// Why one waits, as a page says it for one that cannot go now: `why` is as it
/// is told of one that cannot sleep. None where that is no reason here.
fn waits(why: &str) -> Option<&'static str> {
    Some(match why {
        asleep::WORKING => "Its agent is at work",
        asleep::ASKS => "It asks you something",
        asleep::STOPPED => "Its agent is stopped with Ctrl-Z",
        asleep::LATER => "It goes on by itself later",
        asleep::HELPER => "Its Helper is at work",
        asleep::IN_BACKGROUND => "It goes on in the background",
        _ => return None,
    })
}

impl Core {
    /// Takes up what the Core before kept, once the Terminals are known.
    pub(super) fn take_turns(&mut self) {
        let ids: Vec<u32> = self.terminals.keys().copied().collect();
        self.turns = Turns::load(self.restore_path.clone(), self.owner, &ids);
        self.turns.works = ids.into_iter().filter_map(|id| Some((id, self.layout.since_of(id).filter(|(phase, _)| matches!(phase, Phase::Works | Phase::Asks))?.1))).collect();
        // What was drawn while no Core ran.
        for id in self.turns.ways.keys().copied().collect::<Vec<_>>() {
            self.way_drawn(id);
        }
        self.tell_turns();
    }

    pub(super) fn turns_brought_back(&mut self, owner: restore::Owner, path: &Path, opened: &BTreeMap<u32, u32>) {
        self.turns.brought_back(owner, path, opened);
        self.tell_turns();
    }

    /// Everybody who reads the list hears what has a folder of its own, and
    /// what can come back; and it is kept for the next Core.
    fn tell_turns(&mut self) {
        self.turns.keep(self.owner);
        let made = self.turns.made.iter().filter_map(|(id, made)| Some((*id, made.folders.first()?.clone()))).collect();
        let moved = self.turns.went.iter().filter(|went| !went.chat).map(|went| (went.terminal, went.moved.clone())).collect();
        self.projects.turns_are(Listed { made, moved });
    }

    /// The words of this that are between a worker, or a chat's program, and
    /// its own Core.
    pub(super) fn turn_request(&mut self, client: RawFd, args: &[&str]) -> Result<Reply, String> {
        let text = |text: String| Reply::Text { text };
        let [word, id, rest @ ..] = args else { return Err(crate::projects::UNKNOWN.into()) };
        let id = self.named(id)?;
        if *word != "turn-stands" {
            let who = self.who_asks(client);
            if !who.person() && who.terminal() != Some(id) {
                return Err(NOT_YOURS.into());
            }
        }
        match (*word, rest) {
            ("turn-stands", []) => Ok(text(self.turn_stands(id).text())),
            ("turn-begins", [key]) => self.turn_begins(client, id, key).map(text),
            ("turn-moves", [key, told]) => self.turn_moves(id, key, &J::parse(told).ok_or(crate::projects::UNKNOWN)?, None).map(text),
            ("turn-wakes", [key, told]) => self.turn_wakes(id, key, &J::parse(told).ok_or(crate::projects::UNKNOWN)?).map(text),
            ("turn-waits", [key, told]) => self.turn_waits(id, key, &J::parse(told).ok_or(crate::projects::UNKNOWN)?).map(text),
            ("turn-back", []) => self.turn_back(id).map(text),
            ("turn-warned", []) => {
                self.turns.warned.insert(id, self.typed_in(id));
                Ok(text(String::new()))
            }
            ("turn-settled", []) => {
                self.went_on(id);
                Ok(text(String::new()))
            }
            ("turn-made", [told]) => {
                self.turn_made(id, &J::parse(told).ok_or(crate::projects::UNKNOWN)?);
                Ok(text(String::new()))
            }
            _ => Err(crate::projects::UNKNOWN.into()),
        }
    }

    /// How often something was typed in Terminal `id`.
    fn typed_in(&self, id: u32) -> u64 {
        self.terminals.get(&id).map_or(0, |t| t.rest.typed)
    }

    /// Whether Terminal `id` has no project.
    fn without_project(&self, id: u32) -> bool {
        self.layout.workspaces.get(&id).is_none_or(|row| self.projects.is_temp(row))
    }

    /// `turn-stands ID`: how what is in Terminal `id` stands, as far as the
    /// Core knows. Whoever asks looks at the rest: at the agent, at its
    /// conversation and at the disk.
    fn turn_stands(&mut self, id: u32) -> J {
        if self.turns.ways.get(&id).is_some_and(|way| way.failed.is_none()) {
            self.still_on_its_way(id);
        }
        let row = self.layout.workspaces.get(&id).cloned().unwrap_or_default();
        let mut told = J::obj().with("version", 1u64).with("terminal", f64::from(id)).with("row", row.as_str()).with("none", self.without_project(id));
        // One of a project goes on in another one as well (0.53).
        told.set("moves", true);
        told.set("folder", self.works_at(id).unwrap_or_default());
        if self.turns.warned.get(&id) == Some(&self.typed_in(id)) {
            told.set("warned", true);
        }
        if let Some(went) = self.turns.of(id) {
            told.set("went", went.json());
        }
        if let Some(way) = self.turns.ways.get(&id) {
            let asks = way.wakes.is_none() || self.asks_as_it_wakes(id);
            told.set("way", J::obj().with("key", way.key.as_str()).with("asks", asks).with("failed", way.failed.as_deref().unwrap_or_default()));
            if way.failed.is_none() {
                told.set("waits", waits(if asks { asleep::ASKS } else { asleep::WORKING }).unwrap_or_default());
            }
        }
        if self.layout.opener(id).is_some() || self.aside(id) || self.layout.consultations.latest(id).is_some() {
            return told.with("kind", "other");
        }
        let facts = self.terminals.get(&id).map(|t| facts(id, t, &self.layout));
        // What it is called, for a branch that is made for it.
        if let Some(facts) = &facts {
            told.set("title", if facts.name.is_empty() { facts.title.as_str() } else { &facts.name });
        }
        if let Some((_, chat)) = self.layout.chats().into_iter().find(|(there, _)| *there == id) {
            let told = told.with("kind", "chat").with("chat", chat);
            return match self.chat_program(id) {
                Some(pid) => told.with("pid", f64::from(pid)),
                None => told,
            };
        }
        let sleeper = self.terminals.get(&id).and_then(|t| t.rest.sleeper.as_deref()).map(|sleeper| (sleeper.agent, sleeper.session.clone(), sleeper.again(), sleeper.sleeps()));
        if let Some((agent, session, again, sleeps)) = sleeper {
            let (folder, again) = (again.folder.clone(), again.json());
            told.set("asleep", sleeps);
            told.set("again", again);
            return told.with("kind", "agent").with("agent", agent.name()).with("session", session).with("folder", folder);
        }
        let app = facts.map(|facts| facts.app).unwrap_or_default();
        let agent = Agent::offered(&app).or_else(|| self.terminals.get(&id).and_then(|t| t.typed.agent)).or_else(|| Agent::offered(self.layout.program(id)));
        let Some(agent) = agent.filter(|_| self.live(id)) else { return told.with("kind", "shell") };
        told.set("kind", "agent");
        told.set("agent", agent.name());
        // A Helper or an agent that cannot sleep has no such answer, and is
        // judged by its Status alone.
        match self.stands(id) {
            sleep::Stands::Not(why) => match waits(why) {
                Some(why) => told.set("waits", why),
                None => told.set("bound", why),
            },
            sleep::Stands::Never => match self.layout.since_of(id) {
                Some((Phase::Works, _)) => told.set("waits", waits(asleep::WORKING).unwrap_or_default()),
                Some((Phase::Asks, _)) => told.set("waits", waits(asleep::ASKS).unwrap_or_default()),
                _ => {}
            },
            sleep::Stands::Can(_) => {}
        }
        if let Some(shown) = self.layout.conversation(id) {
            told.set("session", shown.session);
            told.set("pid", f64::from(shown.pid));
            told.set("talks", true);
            if let Some(folder) = shown.folder {
                told.set("told", folder);
            }
        }
        told
    }

    /// `turn-begins ID KEY`: nobody else has it go somewhere until whoever
    /// asks is gone. One that went by the same key already is told as it is.
    fn turn_begins(&mut self, client: RawFd, id: u32, key: &str) -> Result<String, String> {
        if let Some(went) = self.turns.of(id).filter(|went| went.key == key) {
            return Ok(self.turned(went).text());
        }
        if self.turns.going.get(&id).is_some_and(|(by, _)| *by != client) || self.still_on_its_way(id) {
            return Err(ON_ITS_WAY.into());
        }
        self.turns.going.insert(id, (client, key.to_owned()));
        Ok(String::new())
    }

    /// `turn-wakes ID KEY TOLD`: its agent was put to sleep, and is woken in
    /// another folder, by the `command` and the `words` it has its conversation
    /// there by. The list is told what `plan` says once it is there; without
    /// one it comes back from where it went.
    fn turn_wakes(&mut self, id: u32, key: &str, told: &J) -> Result<String, String> {
        let plan = self.may_go(id, told)?;
        let there = Again::read(told).ok_or(crate::projects::UNKNOWN)?;
        let sleeper = self.terminals.get(&id).and_then(|t| t.asleep()).filter(|sleeper| !sleeper.wakes()).ok_or(asleep::BEGAN)?;
        let (again, now) = (sleeper.again(), told.str("session").unwrap_or_default().to_owned());
        let talk = Talked { agent: sleeper.agent.chat_name().to_owned(), before: sleeper.session.clone(), now };
        self.turns.going.remove(&id);
        self.turns.ways.insert(id, Way { key: key.to_owned(), plan, wakes: Some((there, again)), talk: Some(talk), ..Way::default() });
        self.turns.keep(self.owner);
        self.call(id);
        Ok(String::new())
    }

    /// By what the agent that sleeps in Terminal `id` is woken elsewhere, with
    /// the row whose variables it has there: none where it is woken as it
    /// slept.
    pub(super) fn wakes_elsewhere(&self, id: u32) -> Option<(Again, Option<String>)> {
        let way = self.turns.ways.get(&id).filter(|way| way.failed.is_none())?;
        let (there, _) = way.wakes.clone()?;
        let row = match &way.plan {
            Some(plan) => plan.str("row").map(str::to_owned),
            None => self.turns.of(id).and_then(|went| went.was.iter().find(|(one, _)| *one == id)).map(|(_, row)| row.clone()).filter(|row| !row.is_empty()),
        };
        Some((there, row))
    }

    /// `turn-waits ID KEY TOLD`: its agent's own program was told to go, and
    /// asks the person something in its Terminal first. Once it is there, the
    /// list is told.
    fn turn_waits(&mut self, id: u32, key: &str, told: &J) -> Result<String, String> {
        let plan = self.may_go(id, told)?;
        self.turns.going.remove(&id);
        self.turns.ways.insert(id, Way { key: key.to_owned(), plan, ..Way::default() });
        self.turns.keep(self.owner);
        self.sees_it_there(id);
        Ok(String::new())
    }

    /// The plan `told` of one that goes, or none for one that comes back, where
    /// it may.
    fn may_go(&self, id: u32, told: &J) -> Result<Option<J>, String> {
        let plan = told.get("plan").filter(|plan| plan.get("folder").is_some()).cloned();
        match &plan {
            None if self.turns.of(id).is_none() => Err(NO_WAY_BACK.into()),
            _ => Ok(plan),
        }
    }

    /// Whether the one in Terminal `id` is on its way still. One whose program
    /// asked something, and whose person said no to it, stands at its prompt
    /// where it was.
    fn still_on_its_way(&mut self, id: u32) -> bool {
        self.sees_it_there(id);
        let Some(way) = self.turns.ways.get(&id) else { return false };
        let over = way.failed.is_some() || way.over.is_some_and(|since| since.elapsed() >= STAYS);
        if over {
            self.gives_up(id);
        }
        !over
    }

    /// Something was printed in Terminal `id`: one that was told to go may be
    /// there by now, or have been told no. Nobody may ask for it any more.
    pub(super) fn way_drawn(&mut self, id: u32) {
        if self.turns.ways.get(&id).is_some_and(|way| way.wakes.is_none() && way.failed.is_none()) {
            self.looks_after(id, DRAWN);
        }
    }

    fn looks_after(&mut self, id: u32, later: Duration) {
        if !self.turns.looks.contains(&id) && self.kq.after(TIMER + id as usize, later).is_ok() {
            self.turns.looks.insert(id);
        }
    }

    /// The timer of the one in Terminal `id`.
    pub(super) fn turn_timer(&mut self, id: u32) {
        self.turns.looks.remove(&id);
        // At its prompt it stays where it is, unless it says at once that it
        // went.
        if self.still_on_its_way(id)
            && let Some(since) = self.turns.ways.get(&id).and_then(|way| way.over)
        {
            self.looks_after(id, STAYS.saturating_sub(since.elapsed()).max(DRAWN));
        }
    }

    /// The one in Terminal `id` goes nowhere any more: what was made for it
    /// goes.
    fn gives_up(&mut self, id: u32) {
        let Some(way) = self.turns.ways.remove(&id) else { return };
        if let Way { plan: Some(plan), failed: None, .. } = way {
            crate::projects::turning::unmakes(plan);
        }
        self.turns.keep(self.owner);
    }

    /// Looks whether the program that was told to go is there by now.
    fn sees_it_there(&mut self, id: u32) {
        let Some(way) = self.turns.ways.get(&id).filter(|way| way.wakes.is_none() && way.failed.is_none()) else { return };
        let to = match &way.plan {
            Some(plan) => plan.str("folder").map(str::to_owned),
            None => self.turns.of(id).map(|went| went.moved.from.clone()),
        };
        let pid = self.layout.conversation(id).map(|shown| shown.pid);
        let there = to.zip(pid).zip(self.terminals.get(&id)).is_some_and(|((to, pid), t)| crate::chat::is_there(pid, &t.screen, &to));
        if there {
            return self.arrived(id);
        }
        let over = pid.is_none() || self.terminals.get(&id).is_some_and(|t| crate::chat::field_stands(&t.screen, Agent::Claude));
        if let Some(way) = self.turns.ways.get_mut(&id) {
            way.over = over.then(|| way.over.unwrap_or_else(Instant::now));
        }
    }

    /// The agent in Terminal `id` has its conversation where it was to go, or
    /// where it was before: now the list is told.
    pub(super) fn arrived(&mut self, id: u32) {
        // One that did not get there is told of until it goes somewhere again.
        let Some(way) = self.turns.ways.get(&id).filter(|way| way.failed.is_none()).cloned() else { return };
        self.turns.ways.remove(&id);
        let over = match &way.plan {
            Some(plan) => self.turn_moves(id, &way.key, plan, way.talk.clone()).map(|_| {
                if let Some(went) = self.turns.went.iter_mut().find(|went| went.terminal == id) {
                    went.again = way.wakes.as_ref().map(|(_, again)| again.clone());
                }
                self.turns.keep(self.owner);
                crate::projects::turning::settles(plan.clone());
            }),
            None => self.turn_back(id).map(|went| {
                if let Some(went) = J::parse(&went) {
                    crate::projects::turning::cleans(went);
                }
            }),
        };
        // It is there all the same, and says so where it is asked.
        if let Err(why) = over {
            self.turns.ways.insert(id, Way { failed: Some(why), ..way });
            self.turns.keep(self.owner);
        }
    }

    /// The agent that was to wake elsewhere in Terminal `id` did not, for
    /// `why`: it is woken where it was, and what was made for it goes. Whether
    /// there was one.
    pub(super) fn did_not_arrive(&mut self, id: u32, why: &str) -> bool {
        let Some(way) = self.turns.ways.get_mut(&id).filter(|way| way.wakes.is_some() && way.failed.is_none()) else { return false };
        way.failed = Some(format!("{}{}", why.trim_end(), crate::chat::NOTHING_CHANGED));
        if let Some(plan) = way.plan.clone() {
            crate::projects::turning::unmakes(plan);
        }
        self.turns.keep(self.owner);
        self.call(id);
        true
    }

    /// What a workspace made for one that `went` is set up with, a repository at
    /// a time: what runs, where the repository is, its folder there, and what
    /// the work is called.
    fn setups_of(&self, went: &Went) -> Vec<[String; 4]> {
        if went.new != New::Branch {
            return Vec::new();
        }
        let name = self.projects.workspace_title(&went.row).unwrap_or_default();
        let new = self.projects.repositories_of(&went.row).map(|of| of.repositories).unwrap_or_default().into_iter().filter(|one| one.source != one.folder);
        new.filter_map(|one| Some([crate::projects::setup::runs(&one.source)?, one.source, one.folder, name.clone()])).collect()
    }

    fn turned(&self, went: &Went) -> J {
        let told = J::obj().with("id", went.row.as_str()).with("with", J::Arr(went.with(&self.layout).into_iter().map(|id| J::from(f64::from(id))).collect())).with("folder", went.moved.folder.as_str());
        if !went.chat {
            return told;
        }
        let setups = self.setups_of(went).into_iter().map(|[command, root, path, name]| J::obj().with("command", command).with("root", root).with("path", path).with("name", name));
        told.with("setups", J::Arr(setups.collect()))
    }

    /// `turn-moves ID KEY WHERE`: its agent has it there, so that it is there
    /// for everybody now. `folder` is where it works from now on, `from` where
    /// it did, `loose` what stays there. The row is one that is there (`row`),
    /// that of a branch that was just made from `source`, in several
    /// repositories with its `parts` in one `place`, or a new one of just this
    /// folder. Those that work in the very folder come along where it becomes a
    /// project, and where the conversation stays in it. `talk` is the
    /// conversation of one that began again there.
    fn turn_moves(&mut self, id: u32, key: &str, told: &J, talk: Option<Talked>) -> Result<String, String> {
        if let Some(went) = self.turns.of(id).filter(|went| went.key == key) {
            return Ok(self.turned(went).text());
        }
        let folder = told.str("folder").filter(|folder| folder.starts_with('/')).ok_or(crate::projects::UNKNOWN)?;
        // What stands without a project in just this folder may be the row
        // itself a moment later.
        let its = self.layout.workspaces.get(&id).cloned().unwrap_or_default();
        let there = self.projects.without_in(folder, &its).map(str::to_owned);
        let before: Vec<Without> = self.layout.workspaces.values().collect::<BTreeSet<_>>().into_iter().filter_map(|row| self.projects.without(row)).collect();
        let title = told.str("title").unwrap_or_default();
        let (row, new_row) = match (told.str("row"), told.str("source"), told.str("place")) {
            (Some(row), ..) if self.projects.is_temp(row) => return Err(crate::projects::UNKNOWN.into()),
            (Some(row), ..) => {
                self.projects.folder(row)?;
                (row.to_owned(), false)
            }
            (None, Some(source), None) => (self.projects.remember_created(source, folder, title)?, true),
            (None, Some(source), Some(place)) => {
                let parts: Vec<[&str; 2]> = told.arr("parts").iter().filter_map(|part| Some([part.str("id")?, part.str("folder")?])).collect();
                (self.projects.remember_work(source, [folder, place], &parts, title)?.0, true)
            }
            (None, None, _) => self.projects.becomes(folder, &its)?,
        };
        if !new_row && row == its {
            return Err(THERE.into());
        }
        // Only the last way it went is a way back.
        self.turns.went.retain(|went| went.terminal != id);
        let comes = new_row || told.flag("stays");
        let all: Vec<u32> = self.terminals.keys().copied().filter(|one| !self.aside(*one) && self.layout.opener(*one).is_none()).collect();
        let mut was: Vec<(u32, String)> = Vec::new();
        for one in std::iter::once(id).chain(all.into_iter().filter(|one| *one != id)) {
            let old = self.layout.workspaces.get(&one).cloned().unwrap_or_default();
            // The row itself, of what stood there under its id.
            let there = there.as_deref() == Some(old.as_str());
            let none = there || before.iter().any(|without| without.id == old);
            if one != id && !(comes && none && (there || self.works_at(one).as_deref() == Some(folder))) {
                continue;
            }
            was.push((one, old.clone()));
            // Its Helpers are where it is.
            was.extend(self.layout.helpers_of(one).into_iter().map(|helper| (helper, self.layout.workspaces.get(&helper).cloned().unwrap_or_else(|| old.clone()))));
        }
        for (one, _) in &was {
            self.layout.workspaces.insert(*one, row.clone());
        }
        let left = |row: &str| was.iter().any(|(_, old)| old == row);
        let without = before.into_iter().filter(|without| left(&without.id)).collect();
        let loose = told.arr("loose").iter().filter_map(J::as_str).map(str::to_owned).collect();
        self.stands_in(id, folder);
        let same = || self.layout.conversation(id).map(|shown| Talked { agent: shown.agent.to_owned(), before: shown.session.clone(), now: shown.session });
        let talk = if told.flag("chat") || told.flag("stays") { None } else { talk.or_else(same) };
        let went = Went {
            terminal: id,
            key: key.to_owned(),
            moved: Moved { folder: folder.to_owned(), from: told.str("from").unwrap_or_default().to_owned(), loose },
            row: row.clone(),
            new_row,
            new: New::read(told.str("new").unwrap_or_default()),
            was,
            without,
            chat: told.flag("chat"),
            at: seconds(),
            begins: told.flag("begins"),
            again: None,
            talk,
        };
        let answer = self.turned(&went).text();
        self.turns.going.remove(&id);
        self.is_listed(id, &went);
        if went.talk.is_some() {
            tells(id, FOLLOWS_ANEW);
        }
        self.turns.went.push(went);
        self.rows_are_others(id);
        Ok(answer)
    }

    /// The list of old conversations has the one in Terminal `id` where it
    /// `went`, by the name it has there; one without a name gets it once its
    /// agent tells of it. A Claude Code that is the same program all along says
    /// only with its next message where it is to be opened again.
    fn is_listed(&mut self, id: u32, went: &Went) {
        let Some(talk) = &went.talk else { return };
        let listed = talk.listed(&went.moved.folder, &went.moved.from);
        if talk.now.is_empty() {
            self.turns.unnamed.insert(id, listed);
        } else {
            moved::note(&listed);
        }
        self.opens_in(id, talk, &went.moved.folder);
    }

    /// The Claude Code in Terminal `id` that has `talk` is to be opened again in
    /// `folder` from now on; and a Codex, which tells nothing of it once it was
    /// told a folder, is found there.
    fn opens_in(&mut self, id: u32, talk: &Talked, folder: &str) {
        if talk.agent == "codex" {
            self.codexes.remove(&id);
            return self.find_codex(id);
        }
        let shown = self.layout.conversation(id).filter(|shown| shown.agent == "claude" && shown.session == talk.now);
        let told = shown.and_then(|shown| Some((shown.pid, self.layout.resumes_by(id).find(|(pid, _)| *pid == shown.pid)?.1.clone())));
        if let Some((pid, told)) = told {
            self.layout.set_resume(id, pid, Resume { cwd: folder.to_owned(), ..told });
            (self.memory_changed, self.restore_changed) = (true, true);
        }
    }

    /// Whether the agent in Terminal `id` has a name by now for the
    /// conversation it began where that went.
    fn is_named(&mut self, id: u32) {
        let Some(listed) = self.turns.unnamed.get(&id) else { return };
        let Some(shown) = self.layout.conversation(id).filter(|shown| shown.agent == listed.agent && !listed.of.contains(&shown.session)) else { return };
        if let Some(listed) = self.turns.unnamed.remove(&id) {
            moved::note(&moved::Moved { id: shown.session.clone(), ..listed });
        }
        if let Some(talk) = self.turns.went.iter_mut().find(|went| went.terminal == id).and_then(|went| went.talk.as_mut()) {
            talk.now = shown.session;
        }
        self.turns.keep(self.owner);
    }

    /// The folder that what is in Terminal `id` works in: as the program that
    /// has it stands now, a chat's or an agent's own behind a shell too.
    pub(super) fn works_at(&self, id: u32) -> Option<String> {
        if let Some(sleeper) = self.terminals.get(&id).and_then(|t| t.rest.sleeper.as_deref()) {
            return Some(sleeper.folder.clone());
        }
        let shown = self.layout.conversation(id).filter(|_| self.live(id));
        let agent = shown.and_then(|shown| sys::folder(shown.pid).or(shown.folder));
        let top = || self.terminals.get(&id).filter(|t| t.pid > 0 && t.exit_status.is_none()).and_then(|t| sys::folder(t.pid));
        agent.or_else(|| self.chat_program(id).and_then(sys::folder)).or_else(top).or_else(|| self.layout.folder(id).map(str::to_owned))
    }

    /// Terminal `id` stands in `folder` from now on, unless a shell has it,
    /// which stands where it did once its agent is gone.
    fn stands_in(&mut self, id: u32, folder: &str) {
        let shell = SHELLS.contains(&self.layout.program(id));
        if !shell && self.layout.set_folder(id, folder.to_owned()) {
            self.changed.insert(id);
        }
    }

    /// Terminal `id` is in another row than it was in: that one was written in
    /// when the conversation was, everybody is told, and it is kept before
    /// anybody is answered.
    fn rows_are_others(&mut self, id: u32) {
        self.leave_empty();
        self.projects.changed();
        self.wrote_there(id);
        self.tell_turns();
        self.keep_layout_now();
    }

    /// Once a turn, with the Terminals that changed: one whose agent works
    /// went on there, whoever had it do so.
    pub(super) fn tend_turns(&mut self, changed: &[u32]) {
        for &id in changed {
            self.sees_it_there(id);
            self.is_named(id);
            let phase = self.layout.since_of(id);
            self.made_there(id, phase);
            let leaves = self.turns.going.contains_key(&id) || self.turns.ways.get(&id).is_some_and(|way| way.failed.is_none());
            let Some(went) = self.turns.went.iter_mut().find(|went| went.terminal == id && !went.chat) else { continue };
            // On its way back it works for a moment too: at going there, which
            // is no going on, also where it did not get there.
            if leaves {
                if let Some((Phase::Works, since)) = phase {
                    went.at = went.at.max(since + 1);
                }
                continue;
            }
            match phase {
                // The words it begins with there are no one's.
                Some((Phase::Works, since)) if since >= went.at && !went.begins => self.went_on(id),
                Some((Phase::Rests, since)) if went.begins && since > went.at => {
                    went.begins = false;
                    self.turns.keep(self.owner);
                }
                _ => {}
            }
        }
    }

    /// `turn-back ID`: it has no project again, with those that came along,
    /// and the row goes that came with it. What was made on the disk is told
    /// to whoever asks, who looks whether anything is in it. Not once it went
    /// on there.
    fn turn_back(&mut self, id: u32) -> Result<String, String> {
        let at = self.turns.went.iter().position(|went| went.terminal == id).ok_or(NO_WAY_BACK)?;
        let went = self.turns.went[at].clone();
        if self.layout.workspaces.iter().any(|(one, row)| *row == went.row && went.new_row && !went.was.iter().any(|(was, _)| was == one)) {
            return Err(NO_WAY_BACK.into());
        }
        // The project it was in was taken out of the list meanwhile.
        let gone = |row: &str| !row.is_empty() && !went.without.iter().any(|without| without.id == row) && self.projects.row_now(row).is_none();
        if went.was.iter().any(|(one, row)| *one == id && gone(row)) {
            return Err(NO_WAY_BACK.into());
        }
        // A new branch is a piece of work with files of its own: it goes with
        // them, where whoever asks finds nothing changed in it.
        if went.new_row && went.new != New::Branch {
            self.projects.becomes_none(&went.row)?;
        }
        for without in &went.without {
            self.projects.without_again(without)?;
        }
        for (one, old) in &went.was {
            match old.as_str() {
                "" => drop(self.layout.workspaces.remove(one)),
                _ if self.terminals.contains_key(one) => {
                    let row = self.projects.row_now(old).unwrap_or_else(|| old.clone());
                    self.layout.workspaces.insert(*one, row);
                }
                _ => {}
            }
        }
        self.turns.went.remove(at);
        self.turns.going.remove(&id);
        self.turns.unnamed.remove(&id);
        if let Some(talk) = &went.talk {
            moved::back(&talk.agent, &talk.before, &talk.now, &went.moved.from);
            self.opens_in(id, talk, &went.moved.from);
            tells(id, FOLLOWS_ANEW);
        }
        if !went.moved.from.is_empty() {
            self.stands_in(id, &went.moved.from);
        }
        self.rows_are_others(id);
        Ok(went.json().text())
    }

    /// The person went on in Terminal `id`, as they wrote to its agent there:
    /// nothing brings it back from now on, nor what it came with.
    pub(super) fn went_on(&mut self, id: u32) {
        self.settle_turns(|went| went.was.iter().any(|(was, _)| *was == id));
    }

    /// Terminal `id` was opened in `row`: something else was begun there.
    pub(super) fn begun_beside(&mut self, id: u32, row: &str) {
        self.settle_turns(|went| went.row == row && !went.was.iter().any(|(was, _)| *was == id));
    }

    fn settle_turns(&mut self, over: impl Fn(&Went) -> bool) {
        let (over, stay): (Vec<Went>, Vec<Went>) = std::mem::take(&mut self.turns.went).into_iter().partition(|went| over(went));
        self.turns.went = stay;
        if over.is_empty() {
            return;
        }
        self.tell_turns();
        for went in over {
            if went.chat {
                tells(went.terminal, SETTLED);
            }
            // What a new piece of work begins with waited until it was to
            // stay.
            if went.new == New::Branch {
                self.begins_with(&went);
            }
        }
    }

    /// The setup of a branch that was made for a conversation, where its
    /// agent's own program has the Terminal, and the actions that run as a
    /// workspace is made: each in a tab of its own. A chat was told its setup
    /// and runs it itself, as its next step.
    fn begins_with(&mut self, went: &Went) {
        let Ok(folder) = self.projects.folder(&went.row) else { return };
        let setups = if went.chat { Vec::new() } else { self.setups_of(went) };
        if !setups.is_empty()
            && let Ok((shell, env)) = projects::startup("", "", None, &Default::default())
        {
            self.begin = setups;
            let _ = self.open_in(&shell, &folder, &env, None, Some(&went.row), None);
            self.begin.clear();
        }
        self.open_made_actions(&went.row, &folder);
    }

    /// Terminal `id` is gone, and all that was known of it.
    pub(super) fn forget_turned(&mut self, id: u32) {
        let (went, made) = (self.turns.went.len(), self.turns.made.len());
        self.turns.went.retain(|went| went.terminal != id);
        self.turns.went.iter_mut().for_each(|went| went.was.retain(|(was, _)| *was != id));
        self.turns.made.remove(&id);
        self.turns.unnamed.remove(&id);
        self.turns.works.remove(&id);
        self.turns.going.remove(&id);
        self.turns.warned.remove(&id);
        self.gives_up(id);
        if (went, made) != (self.turns.went.len(), self.turns.made.len()) {
            self.tell_turns();
        }
    }

    /// What the agent in Terminal `id` does since when is its `phase`: once its
    /// turn is over, somebody looks for the folders it made, where it has no
    /// project. Another conversation made none of them.
    fn made_there(&mut self, id: u32, phase: Option<(Phase, u64)>) {
        let shown = self.layout.conversation(id);
        if shown.as_ref().is_some_and(|shown| self.turns.made.get(&id).is_some_and(|made| made.of != shown.session)) {
            self.turns.made.remove(&id);
            self.tell_turns();
        }
        match phase {
            Some((Phase::Works, since)) => drop(self.turns.works.entry(id).or_insert(since)),
            Some((Phase::Asks, _)) => {}
            _ => {
                let Some(since) = self.turns.works.remove(&id) else { return };
                let chat = || self.layout.chats().iter().any(|(there, _)| *there == id);
                if shown.is_some() && self.without_project(id) && self.layout.opener(id).is_none() && !chat() {
                    crate::projects::turning::finds_made(id, since);
                }
            }
        }
    }

    /// `turn-made ID TOLD`: the folders that its agent made in the conversation
    /// it has now, as somebody looked at them once its turn was over.
    fn turn_made(&mut self, id: u32, told: &J) {
        let made = There::read(told);
        let before = if made.folders.is_empty() { self.turns.made.remove(&id) } else { self.turns.made.insert(id, made.clone()) };
        if before.unwrap_or_default().folders != made.folders {
            self.tell_turns();
        }
    }
}

/// Tells a chat that it has gone on where it is: what the person began beside it
/// there is nothing its own program can see.
const SETTLED: &str = "turn-settled";
/// Has what follows the conversation in a Terminal end, for the next that
/// anybody reads to begin where that works now: its paths, its files and what
/// its page says of the folder are of the one it was in.
const FOLLOWS_ANEW: &str = "yield";

/// Says `what` to the program that shows what is said in Terminal `id`, if one
/// does. A thread does it, as the Core waits for no program.
fn tells(id: u32, what: &'static str) {
    let told = move || {
        let Some(mut stream) = crate::chat::reach_running(id) else { return };
        let key = crate::chat::journal_id();
        let words = format!("{}\n{}\n", J::obj().with("hello", 1u64).with("app", "moonship").with("last", 0u64).text(), J::obj().with("key", key).with("do", what).text());
        let _ = stream.set_write_timeout(Some(TOLD));
        let _ = std::io::Write::write_all(&mut stream, words.as_bytes());
        // It reads what was written before it closes on its side.
        let _ = stream.set_read_timeout(Some(TOLD));
        let _ = stream.shutdown(std::net::Shutdown::Write);
        let _ = std::io::copy(&mut stream, &mut std::io::sink());
    };
    let _ = std::thread::Builder::new().name("turned".into()).spawn(told);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn went() -> Went {
        let row = |c: char| c.to_string().repeat(32);
        Went {
            terminal: 7,
            key: "k".into(),
            moved: Moved { folder: "/home/dev/hava-durumu".into(), from: "/home/dev".into(), loose: vec!["a.py".into()] },
            row: row('a'),
            new_row: true,
            new: New::Folder,
            was: vec![(7, row('b')), (9, row('b'))],
            without: vec![Without { id: row('b'), folder: "/home/dev".into(), title: "Home".into() }],
            chat: false,
            at: 1000,
            begins: false,
            again: None,
            talk: Some(Talked { agent: "claude".into(), before: "x".into(), now: "x".into() }),
        }
    }

    #[test]
    fn what_went_is_read_as_it_was_kept() {
        for (new, chat) in [(New::Nothing, true), (New::Folder, false), (New::Branch, true)] {
            let again = Again::read(&J::parse(r#"{"folder":"/home/dev","command":["codex","resume","x"],"words":[],"there":true}"#).unwrap());
            let went = Went { new, chat, begins: chat, again: again.filter(|_| !chat), ..went() };
            assert_eq!(Went::read(&J::parse(&went.json().text()).unwrap()), Some(went));
        }
    }

    /// After a restart of the computer the Terminals have other numbers: what
    /// went is known by those, and what did not come back is forgotten.
    #[test]
    fn what_went_is_known_by_the_numbers_the_terminals_have_after_a_restart() {
        let folder = std::env::temp_dir().join(format!("moonship-turned-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (restore, path) = (folder.join("restore"), folder.join("restore.turned"));
        let tabs = |owner| restore::write(&restore, &restore::encode(owner, &Layout::default(), &[], &BTreeMap::new())).unwrap();
        tabs((41, 1000));
        let mut turns = Turns { beside: Some(restore.clone()), went: vec![went(), Went { terminal: 8, ..went() }], ..Turns::default() };
        turns.made.insert(9, There { of: "one".into(), folders: vec![Made::of("/home/dev/notes")] });
        turns.unnamed.insert(7, went().talk.unwrap().listed("/home/dev/notes", "/home/dev"));
        turns.keep((41, 1000));
        // The same Keeper: those whose Terminals are there.
        let same = Turns::load(Some(restore.clone()), (41, 1000), &[7, 9]);
        assert_eq!((same.went, same.made.len(), same.unnamed.len()), (vec![went()], 1, 1));
        // Another one: none until they are back.
        let mut other = Turns::load(Some(restore.clone()), (52, 2000), &[1, 2]);
        assert!(other.went.is_empty() && other.made.is_empty());
        // What waits for that is not written over.
        other.keep((52, 2000));
        assert!(Turns::load(Some(restore.clone()), (41, 1000), &[7]).went.len() == 1);
        other.brought_back((40, 1000), &path, &BTreeMap::from([(7, 1), (9, 2)]));
        assert!(other.went.is_empty() && other.made.is_empty());
        for _ in 0..2 {
            other.brought_back((41, 1000), &path, &BTreeMap::from([(7, 1), (9, 2)]));
        }
        assert_eq!((other.went[0].terminal, other.went[0].was.iter().map(|(id, _)| *id).collect::<Vec<_>>()), (1, vec![1, 2]));
        assert_eq!((other.went.len(), other.made.get(&2).map(|made| made.folders.len())), (1, Some(1)));
        // And as its own are kept, those of before are put where they wait: the
        // tab that did not come back may yet.
        other.keep((52, 2000));
        let waits = restore::waits::waits(&restore, (52, 2000), &BTreeMap::new());
        assert!(waits.sessions.is_empty() && !restore.exists() && path.exists());
        let folder_of = std::fs::read_dir(folder.join("restore.waits")).unwrap().next().unwrap().unwrap().path();
        assert!(std::fs::read_to_string(folder_of.join("turned")).unwrap().contains(r#""keeper":41"#));
        // One that does not read for a moment is not written over: what came
        // since is put to what it says once it does.
        let mode = |mode| std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
        mode(0o000);
        let mut late = Turns::load(Some(restore.clone()), (52, 2000), &[1, 2, 3]);
        late.went.push(Went { terminal: 3, ..went() });
        late.keep((52, 2000));
        mode(0o600);
        assert_eq!(std::fs::read(&path).unwrap(), other.kept);
        late.keep((52, 2000));
        let all = Turns::load(Some(restore.clone()), (52, 2000), &[1, 2, 3]);
        let mut ids: Vec<u32> = all.went.iter().map(|went| went.terminal).collect();
        ids.sort_unstable();
        assert_eq!((ids, all.made.len()), (vec![1, 3], 1));
        // Nothing left, no file left.
        (other.went, other.made) = Default::default();
        other.kept = all.kept;
        other.keep((52, 2000));
        assert!(!path.exists());
        std::fs::remove_dir_all(folder).unwrap();
    }
}

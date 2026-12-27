//! What has no project goes to one (0.50): a conversation, as a chat or in its
//! agent's own program, or a shell with the folder it stands in. Whoever asks
//! has the agent take it up there first (`projects::turning`, a chat's own
//! program for a chat); only then this computer's list is another, here, all
//! at once. And here is kept what the way back needs, for as long as nothing
//! was sent there and nothing else was begun: which comes first is decided on
//! this one loop.
use super::*;
use crate::asleep;
use crate::chat::js::J;
use crate::projects::turn::{Listed, Made, Moved};
use crate::projects::Without;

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
        })
    }
}

/// What the Core keeps of it, in a file beside the list of projects.
#[derive(Default)]
pub(super) struct Turns {
    path: Option<PathBuf>,
    went: Vec<Went>,
    /// The folders that the agents in Terminals made without a project, the
    /// one worked in last first.
    made: BTreeMap<u32, Vec<Made>>,
    /// The Terminals of a Keeper before, until they are brought back.
    before: Option<(Vec<Went>, BTreeMap<u32, Vec<Made>>)>,
    /// Those on their way, each with who asked and by which key.
    going: BTreeMap<u32, (RawFd, String)>,
    /// What the file holds.
    kept: Vec<u8>,
}

impl Turns {
    /// As the Core before left it: `ids` are the Terminals there are, where the
    /// file is of the Keeper this one runs under.
    fn load(path: Option<PathBuf>, owner: restore::Owner, ids: &[u32]) -> Self {
        let kept = path.as_deref().and_then(|path| crate::projects::read_private(path, MOST).ok().flatten()).unwrap_or_default();
        let mut turns = Self { path, ..Self::default() };
        let Some(told) = std::str::from_utf8(&kept).ok().and_then(J::parse) else { return turns };
        let went: Vec<Went> = told.arr("went").iter().filter_map(Went::read).collect();
        let made = told.arr("made").iter().filter_map(|one| Some((one.num("terminal")? as u32, one.arr("folders").iter().filter_map(Made::read).collect()))).collect();
        if (told.num("keeper"), told.num("since")) == (Some(f64::from(owner.0)), Some(owner.1 as f64)) {
            (turns.went, turns.made) = (went, made);
            turns.went.retain(|went| ids.contains(&went.terminal));
            turns.made.retain(|id, _| ids.contains(id));
        } else {
            turns.before = Some((went, made));
        }
        turns.kept = kept;
        turns
    }

    /// The Terminals of the Keeper before are back, by the numbers they have
    /// now.
    fn brought_back(&mut self, opened: &BTreeMap<u32, u32>) {
        let Some((went, made)) = self.before.take() else { return };
        for mut one in went {
            let Some(terminal) = opened.get(&one.terminal) else { continue };
            one.terminal = *terminal;
            one.was = one.was.into_iter().filter_map(|(id, row)| Some((*opened.get(&id)?, row))).collect();
            self.went.push(one);
        }
        self.made.extend(made.into_iter().filter_map(|(id, made)| Some((*opened.get(&id)?, made))));
    }

    fn keep(&mut self, owner: restore::Owner) {
        let Some(path) = &self.path else { return };
        let went = self.went.iter().map(Went::json).collect();
        let folders = |made: &[Made]| J::Arr(made.iter().map(Made::json).collect());
        let made = self.made.iter().map(|(id, made)| J::obj().with("terminal", f64::from(*id)).with("folders", folders(made))).collect();
        let nothing = self.went.is_empty() && self.made.is_empty();
        let bytes = if nothing { Vec::new() } else { J::obj().with("version", 1u64).with("keeper", f64::from(owner.0)).with("since", owner.1).with("went", J::Arr(went)).with("made", J::Arr(made)).text().into_bytes() };
        // Those of a Keeper before wait for their Terminals, until something
        // else goes.
        if bytes == self.kept || nothing && self.before.is_some() {
            return;
        }
        self.before = None;
        let kept = if nothing { std::fs::remove_file(path).or_else(|e| if e.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(e) }) } else { restore::write(path, &bytes) };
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
const MOST: usize = 1 << 20;
/// How many folders are kept of one Terminal.
const FOLDERS: usize = 8;

const IN_ONE: &str = "It is in a project already.";
const ON_ITS_WAY: &str = "It is on its way to a project already.";
const NO_WAY_BACK: &str = "It has gone on there since, so it cannot be taken back.";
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
        let path = self.restore_path.as_deref().map(|path| crate::projects::beside(path, ".turned"));
        let ids: Vec<u32> = self.terminals.keys().copied().collect();
        self.turns = Turns::load(path, self.owner, &ids);
        self.tell_turns();
    }

    pub(super) fn turns_brought_back(&mut self, opened: &BTreeMap<u32, u32>) {
        self.turns.brought_back(opened);
        self.tell_turns();
    }

    /// Everybody who reads the list hears what has a folder of its own, and
    /// what can come back; and it is kept for the next Core.
    fn tell_turns(&mut self) {
        self.turns.keep(self.owner);
        let made = self.turns.made.iter().filter_map(|(id, made)| Some((*id, made.first()?.clone()))).collect();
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
            ("turn-moves", [key, told]) => self.turn_moves(id, key, &J::parse(told).ok_or(crate::projects::UNKNOWN)?).map(text),
            ("turn-back", []) => self.turn_back(id).map(text),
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

    /// Whether Terminal `id` has no project.
    fn without_project(&self, id: u32) -> bool {
        self.layout.workspaces.get(&id).is_none_or(|row| self.projects.is_temp(row))
    }

    /// `turn-stands ID`: how what is in Terminal `id` stands, as far as the
    /// Core knows. Whoever asks looks at the rest: at the agent, at its
    /// conversation and at the disk.
    fn turn_stands(&mut self, id: u32) -> J {
        let row = self.layout.workspaces.get(&id).cloned().unwrap_or_default();
        let mut told = J::obj().with("version", 1u64).with("terminal", f64::from(id)).with("row", row.as_str()).with("none", self.without_project(id));
        told.set("folder", self.works_at(id).unwrap_or_default());
        if let Some(went) = self.turns.of(id) {
            told.set("went", went.json());
        }
        if self.layout.opener(id).is_some() || self.aside(id) || self.layout.consultations.latest(id).is_some() {
            return told.with("kind", "other");
        }
        if let Some((_, chat)) = self.layout.chats().into_iter().find(|(there, _)| *there == id) {
            return told.with("kind", "chat").with("chat", chat);
        }
        let sleeper = self.terminals.get(&id).and_then(|t| t.rest.sleeper.as_deref()).map(|sleeper| (sleeper.agent, sleeper.session.clone(), sleeper.folder.clone(), sleeper.sleeps()));
        if let Some((agent, session, folder, sleeps)) = sleeper {
            told.set("asleep", sleeps);
            return told.with("kind", "agent").with("agent", agent.name()).with("session", session).with("folder", folder);
        }
        let app = self.terminals.get(&id).map(|t| facts(id, t, &self.layout).app).unwrap_or_default();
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
        if !self.without_project(id) {
            return Err(IN_ONE.into());
        }
        if self.turns.going.get(&id).is_some_and(|(by, _)| *by != client) {
            return Err(ON_ITS_WAY.into());
        }
        self.turns.going.insert(id, (client, key.to_owned()));
        Ok(String::new())
    }

    fn turned(&self, went: &Went) -> J {
        J::obj().with("id", went.row.as_str()).with("with", J::Arr(went.with(&self.layout).into_iter().map(|id| J::from(f64::from(id))).collect())).with("folder", went.moved.folder.as_str())
    }

    /// `turn-moves ID KEY WHERE`: its agent has it there, so that it is there
    /// for everybody now. `folder` is where it works from now on, `from` where
    /// it did, `loose` what stays there. The row is one that is there (`row`),
    /// that of a branch that was just made from `source`, in several
    /// repositories with its `parts` in one `place`, or a new one of just this
    /// folder. Those that work in the very folder come along where it becomes a
    /// project, and where the conversation stays in it.
    fn turn_moves(&mut self, id: u32, key: &str, told: &J) -> Result<String, String> {
        if let Some(went) = self.turns.of(id).filter(|went| went.key == key) {
            return Ok(self.turned(went).text());
        }
        if !self.without_project(id) {
            return Err(IN_ONE.into());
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
        };
        let answer = self.turned(&went).text();
        self.turns.going.remove(&id);
        self.turns.went.push(went);
        self.rows_are_others(id);
        Ok(answer)
    }

    /// The folder that what is in Terminal `id` works in: as the program that
    /// has it stands now, a chat's or an agent's own behind a shell too.
    fn works_at(&self, id: u32) -> Option<String> {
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
        self.projects.sweep(&self.layout.workspaces);
        self.projects.changed();
        if let Some((wrote, looked)) = self.list.rows.times(crate::rows::Place::Terminal, &id.to_string()) {
            self.note(id, wrote, looked);
        }
        self.tell_turns();
        self.keep_layout_now();
    }

    /// Once a turn, with the Terminals that changed: one whose agent works
    /// went on there, whoever had it do so.
    pub(super) fn tend_turns(&mut self, changed: &[u32]) {
        for &id in changed {
            let phase = self.layout.since_of(id);
            let Some(went) = self.turns.went.iter_mut().find(|went| went.terminal == id && !went.chat) else { continue };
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
                _ if self.terminals.contains_key(one) => drop(self.layout.workspaces.insert(*one, old.clone())),
                _ => {}
            }
        }
        self.turns.went.remove(at);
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
                tell_settled(went.terminal);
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
    /// workspace is made: each in a tab of its own. A chat runs the setup
    /// itself, as its next step.
    fn begins_with(&mut self, went: &Went) {
        let Ok(folder) = self.projects.folder(&went.row) else { return };
        if !went.chat {
            let name = self.projects.workspace_title(&went.row).unwrap_or_default();
            let new = self.projects.repositories_of(&went.row).map(|of| of.repositories).unwrap_or_default().into_iter().filter(|one| one.source != one.folder);
            let setups: Vec<[String; 4]> = new.filter_map(|one| Some([crate::projects::setup::runs(&one.source)?, one.source, one.folder, name.clone()])).collect();
            if !setups.is_empty()
                && let Ok((shell, env)) = projects::startup("", "", None, &Default::default())
            {
                self.begin = setups;
                let _ = self.open_in(&shell, &folder, &env, None, Some(&went.row), None);
                self.begin.clear();
            }
        }
        self.open_made_actions(&went.row, &folder);
    }

    /// Terminal `id` is gone, and all that was known of it.
    pub(super) fn forget_turned(&mut self, id: u32) {
        let (went, made) = (self.turns.went.len(), self.turns.made.len());
        self.turns.went.retain(|went| went.terminal != id);
        self.turns.went.iter_mut().for_each(|went| went.was.retain(|(was, _)| *was != id));
        self.turns.made.remove(&id);
        self.turns.going.remove(&id);
        if (went, made) != (self.turns.went.len(), self.turns.made.len()) {
            self.tell_turns();
        }
    }

    /// `turn-made ID TOLD`: the folders that its agent made, as somebody
    /// looked at them once its turn was over.
    fn turn_made(&mut self, id: u32, told: &J) {
        let mut made: Vec<Made> = told.arr("made").iter().filter_map(Made::read).collect();
        made.truncate(FOLDERS);
        let before = if made.is_empty() { self.turns.made.remove(&id) } else { self.turns.made.insert(id, made.clone()) };
        if before.unwrap_or_default() != made {
            self.tell_turns();
        }
    }
}

/// Tells the chat in Terminal `id` that it has gone on where it is: what the
/// person began beside it there is nothing its own program can see. A thread
/// does it, as the Core waits for no program.
fn tell_settled(id: u32) {
    let told = move || {
        let Some(mut stream) = crate::chat::reach_running(id) else { return };
        let key = crate::chat::journal_id();
        let words = format!("{}\n{}\n", J::obj().with("hello", 1u64).with("app", "moonship").with("last", 0u64).text(), J::obj().with("key", key).with("do", "turn-settled").text());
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
        }
    }

    #[test]
    fn what_went_is_read_as_it_was_kept() {
        for (new, chat) in [(New::Nothing, true), (New::Folder, false), (New::Branch, true)] {
            let went = Went { new, chat, begins: chat, ..went() };
            assert_eq!(Went::read(&J::parse(&went.json().text()).unwrap()), Some(went));
        }
    }

    /// After a restart of the computer the Terminals have other numbers: what
    /// went is known by those, and what did not come back is forgotten.
    #[test]
    fn what_went_is_known_by_the_numbers_the_terminals_have_after_a_restart() {
        let folder = std::env::temp_dir().join(format!("moonship-turned-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("restore.turned");
        let mut turns = Turns { path: Some(path.clone()), went: vec![went(), Went { terminal: 8, ..went() }], ..Turns::default() };
        turns.made.insert(9, vec![Made::of("/home/dev/notes")]);
        turns.keep((41, 1000));
        // The same Keeper: those whose Terminals are there.
        let same = Turns::load(Some(path.clone()), (41, 1000), &[7, 9]);
        assert_eq!((same.went, same.made.len()), (vec![went()], 1));
        // Another one: none until they are back.
        let mut other = Turns::load(Some(path.clone()), (52, 2000), &[1, 2]);
        assert!(other.went.is_empty() && other.made.is_empty());
        // What waits for that is not written over.
        other.keep((52, 2000));
        assert!(Turns::load(Some(path.clone()), (41, 1000), &[7]).went.len() == 1);
        other.brought_back(&BTreeMap::from([(7, 1), (9, 2)]));
        assert_eq!((other.went[0].terminal, other.went[0].was.iter().map(|(id, _)| *id).collect::<Vec<_>>()), (1, vec![1, 2]));
        assert_eq!((other.went.len(), other.made.get(&2).map(Vec::len)), (1, Some(1)));
        // Nothing left, no file left.
        (other.went, other.made) = Default::default();
        other.keep((52, 2000));
        assert!(!path.exists());
        std::fs::remove_dir_all(folder).unwrap();
    }
}

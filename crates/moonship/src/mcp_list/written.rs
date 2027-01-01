//! The person's servers in the lists of those agents that read them from
//! nowhere else: Codex's `config.toml` and Antigravity's `mcp_config.json`,
//! once a person said yes to that. Moonship puts its entries there, takes
//! them out again and changes nothing beside them. Codex writes its file
//! itself, and what it made of it is looked at before it stays; in
//! Antigravity's only the bytes of the entries change.
//!
//! An entry is Moonship's for as long as it reads as Moonship wrote it, which
//! its digest tells. One that a person changed is theirs from then on, and
//! one they took out by hand is turned off. A list that cannot be changed
//! keeps no agent from starting: why is kept for the page.

use super::given::{self, Ours};
use super::{List, Refused, Server, Written, own, read};
use crate::agents::{Agent, environment};
use crate::chat::js::J;
use crate::profiles::Profiles;
use crate::usage::codex::Server as Codex;
use crate::{hooks, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// How long Codex may take to change its list, and how much it may say then:
/// all its settings are in that.
const LIMIT: Duration = Duration::from_secs(10);
const MOST: usize = 16 << 20;
const TOO_LARGE: &str = "it is too large to be read";
/// Since when Codex has the headers of an address told by a command.
const TELLS_HEADERS: &str = "0.148.0";

/// The agents that read their servers from a list of their own alone.
pub const OWN: [Agent; 2] = [Agent::Codex, Agent::Antigravity];

type Entries = Vec<(String, J)>;

/// A list of an agent's own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub agent: Agent,
    /// The folder it is in; Codex's home.
    home: PathBuf,
    /// The agent's program: Codex's changes its list.
    program: PathBuf,
    /// No profile has the agent keep its own there any more: what Moonship
    /// wrote there goes.
    pub left: bool,
}

/// What stands in such a list.
#[derive(Debug, Default)]
struct Standing {
    text: String,
    /// Who may read and write the file.
    mode: u32,
    entries: Entries,
    /// Of all that decides whether it can be changed.
    state: String,
}

/// What is to be done to a list.
#[derive(Debug, Default, PartialEq)]
struct Plan {
    put: Vec<Put>,
    take: Vec<String>,
    /// Of all of this, and of the list as it stands.
    due: String,
}

#[derive(Debug, PartialEq)]
struct Put {
    name: String,
    entry: J,
    /// Moonship's own entry of that name, as it stands there now.
    instead: Option<J>,
    /// What stands in it may be a key: a header, or a part of the address.
    keyed: bool,
}

/// What an entry hangs on beside its server.
struct Around {
    ours: Ours,
    /// This Codex asks no command for an address's headers.
    old: bool,
    /// The projects whose servers Codex puts together with the person's, each
    /// by the name of its folder.
    projects: Vec<(String, Entries)>,
}

/// Why a server cannot stand in a list.
struct Cannot {
    why: String,
    fixed: bool,
}

/// Why a list was not changed.
#[derive(Debug, PartialEq)]
enum Not {
    /// Another program saved it since it was read: all of that is there, and
    /// it is gone over again.
    Moved,
    Because(String),
}

impl From<&str> for Not {
    fn from(why: &str) -> Not {
        Not::Because(why.to_owned())
    }
}

/// What tells whether an entry was changed: all it says in one order, without
/// what Codex keeps there of its person's answers for the server's tools.
pub fn digest(entry: &J) -> String {
    fn sorted(value: &J) -> J {
        match value {
            J::Arr(all) => J::Arr(all.iter().map(sorted).collect()),
            J::Obj(members) => {
                let mut members: Vec<(String, J)> = members.iter().map(|(name, value)| (name.clone(), sorted(value))).collect();
                members.sort_by(|one, other| one.0.cmp(&other.0));
                J::Obj(members)
            }
            other => other.clone(),
        }
    }
    let mut entry = sorted(entry);
    entry.remove("tools");
    if entry.flag("enabled") {
        entry.remove("enabled");
    }
    digest_of(&entry.text())
}

fn digest_of(text: &str) -> String {
    crate::sys::sha256(text.as_bytes())[..8].iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The lists of the agents installed here: Codex's in each of its homes, the
/// usual one first, each home once; and those that `list` says Moonship wrote
/// into and no profile has any more.
pub fn places(installed: &[Agent], profiles: &Profiles, list: &List) -> Vec<Place> {
    let mut places: Vec<Place> = Vec::new();
    for agent in OWN.into_iter().filter(|agent| installed.contains(agent)) {
        let program = agent.program().unwrap_or_else(|| PathBuf::from(agent.name()));
        let own = profiles.list.iter().filter(|profile| profile.agent == agent).filter_map(|profile| Some((profile.keeps().filter(|home| home.is_dir())?, profile.runs().unwrap_or_else(|| program.clone()), false)));
        let usual = usual_home(agent).map(|home| (home, program.clone(), false));
        // While no login shell answers, the usual one may be another than
        // this process takes for it, and while a profile does not read it may
        // be that one's: none is left then.
        let known = profiles.sure(agent).is_ok() && environment::login_path().is_some();
        let left = list.written.iter().filter(|entry| known && entry.agent == agent.name()).map(|entry| (PathBuf::from(&entry.home), program.clone(), true));
        for (home, program, left) in usual.into_iter().chain(own).chain(left) {
            if !places.iter().any(|known| known.is(agent.name(), &home)) {
                places.push(Place { agent, home, program, left });
            }
        }
    }
    places
}

/// Where `agent` keeps its own in a Terminal opened now; none while the login
/// shell does not say so, as it may be any then.
fn usual_home(agent: Agent) -> Option<PathBuf> {
    let shell = environment::shell().ok()?;
    home_of(agent, &|name| shell.variable(name))
}

fn home_of(agent: Agent, variables: own::Variables) -> Option<PathBuf> {
    match agent {
        Agent::Codex => own::codex_home(variables),
        Agent::Antigravity => Some(own::antigravity_file(variables)?.parent()?.to_owned()),
        _ => None,
    }
    .filter(|home| home.is_absolute())
}

/// Brings the list of its own that `agent` finds by `variables` up to the
/// person's, before `program` starts it in `folder`: where that is due, and
/// where an entry of the project would not go together with one of
/// Moonship's. A list that no profile has, and that Moonship has written
/// nothing into, is one the person was not asked about: it stays as it is.
pub fn before(agent: Agent, variables: own::Variables, program: &Path, folder: &Path) {
    let Some((home, path)) = home_of(agent, variables).zip(super::started_with()) else { return };
    let Some(list) = super::read_at(&path).ok().filter(|list| list.reaches(agent.name())) else { return };
    let place = Place { agent, home, program: program.to_owned(), left: false };
    let mut known = list.written.iter().map(|entry| (&entry.agent, &entry.home)).chain(list.refused.iter().map(|row| (&row.agent, &row.home)));
    if known.any(|(agent, home)| place.is(agent, Path::new(home))) || crate::profiles::homes().iter().any(|(_, agent, home)| place.is(agent.name(), home)) {
        settle(&path, &[place], Some(folder), false);
    }
}

/// Brings all of them up to the person's list, as Moonship itself starts: the
/// program they name may lie elsewhere now. What agents of before were given
/// goes.
pub fn freshen() {
    given::sweep();
    if let Some(path) = super::started_with()
        && let Some(list) = super::read_at(&path).ok().filter(|list| OWN.iter().any(|agent| list.reaches(agent.name())))
    {
        settle(&path, &places(&crate::profiles::installed(), &crate::profiles::read(), &list), None, true);
    }
}

/// Takes Moonship's entries out of the lists that those of `agents` have
/// themselves, or with `dry` only tells which: each list, and why it could not
/// be changed. The person's answer for them is no from then on.
pub fn take_out(agents: &[Agent], dry: bool) -> Result<Vec<(Place, Option<String>)>, String> {
    let Some(path) = super::started_with() else { return Ok(Vec::new()) };
    let list = super::read_at(&path)?;
    let of: Vec<Agent> = OWN.into_iter().filter(|agent| agents.contains(agent) && list.reaches(agent.name())).collect();
    if of.is_empty() {
        return Ok(Vec::new());
    }
    // One that does not read may have them as well.
    let mut places = places(&of, &crate::profiles::read(), &list);
    places.retain(|place| place.ours(&list).is_none_or(|ours| !ours.is_empty()));
    if dry {
        return Ok(places.into_iter().map(|place| (place, None)).collect());
    }
    super::update_at(&path, |list| of.iter().try_for_each(|agent| list.answer(agent.name(), false, &[])))?;
    settle(&path, &places, None, true);
    let list = super::read_at(&path)?;
    let why = |place: &Place| {
        let refused = list.refused.iter().find(|row| place.is(&row.agent, Path::new(&row.home))).map(|row| row.why.clone());
        place.ours(&list).is_none_or(|ours| !ours.is_empty()).then(|| refused.unwrap_or_else(|| "another change of it did not end".into()))
    };
    Ok(places.iter().map(|place| (place.clone(), why(place))).collect())
}

/// The names of Moonship's entries that stand in the list of the Codex that
/// `variables` tell the home of.
pub fn in_codex(variables: own::Variables) -> Vec<String> {
    let Some((home, path)) = home_of(Agent::Codex, variables).zip(super::started_with()) else { return Vec::new() };
    let place = Place { agent: Agent::Codex, home, program: PathBuf::new(), left: false };
    place.ours(&super::read_at(&path).unwrap_or_default()).unwrap_or_default()
}

/// Brings `places` to what the list in the file at `path` says. What could
/// not be done before is tried again only where something changed since, or
/// where this is to be done `again`.
pub fn settle(path: &Path, places: &[Place], folder: Option<&Path>, again: bool) {
    let due = |place: &&Place| {
        let Ok(list) = super::read_at(path) else { return false };
        // Almost always nothing is, and then no lock is waited for.
        list.reaches(place.agent.name()) && {
            let mut after = list.clone();
            let Some(around) = place.around(&list, path, folder) else { return false };
            let plan = place.plan(&mut after, &place.read(), &around);
            after != list || !plan.is_empty() && (again || !after.refused.iter().any(|row| row.due == plan.due))
        }
    };
    let due: Vec<&Place> = places.iter().filter(due).collect();
    if due.is_empty() {
        return;
    }
    // One at a time: two would each find what the other is about to change.
    if let Ok(_held) = crate::projects::settings::hold(&path.with_file_name("mcp-servers-own"), "") {
        for place in due {
            place.settle(path, folder);
        }
    }
}

impl Plan {
    fn is_empty(&self) -> bool {
        self.put.is_empty() && self.take.is_empty()
    }

    fn names(&self) -> Vec<&str> {
        self.put.iter().map(|put| &put.name).chain(&self.take).map(String::as_str).collect()
    }
}

impl Around {
    /// `server` as it is to stand in the list of `agent`, where `there`
    /// stands now. The Moonship that one names stays in it for as long as it
    /// is there: a person may have two, and each would put its own.
    fn entry(&self, agent: Agent, server: &Server, there: Option<&J>) -> Result<J, Cannot> {
        let ours = there.and_then(|there| self.ours.as_in(there)).unwrap_or_else(|| self.ours.clone());
        if agent == Agent::Antigravity {
            return ours.antigravity(server).map_err(|why| Cannot { why, fixed: false });
        }
        if let Some((project, _)) = self.projects.iter().find(|(_, entries)| own::codex_clashes(entries, server)) {
            return Err(Cannot { why: format!("The project {project} has a “{}” of its own, which Codex would mix with this one", server.name), fixed: true });
        }
        if self.old && server.is_address() && !server.values.is_empty() {
            return Err(Cannot { why: "Update Codex to give it this server".into(), fixed: true });
        }
        Ok(ours.codex(server))
    }
}

impl Place {
    pub fn file(&self) -> PathBuf {
        self.home.join(if self.agent == Agent::Codex { own::CODEX_FILE } else { own::ANTIGRAVITY_FILE })
    }

    /// Whether it is the list that the agent called `agent` has in `home`.
    pub fn is(&self, agent: &str, home: &Path) -> bool {
        self.agent.name() == agent && crate::agents::same(home, &self.home)
    }

    /// The names of Moonship's entries that stand there now, by what `list`
    /// knows of them. None where there may be some and it does not read.
    fn ours(&self, list: &List) -> Option<Vec<String>> {
        let known: Vec<&Written> = list.written.iter().filter(|entry| self.is(&entry.agent, Path::new(&entry.home)) && !entry.digest.is_empty()).collect();
        if known.is_empty() {
            return Some(Vec::new());
        }
        let entries = self.read().ok()?.unwrap_or_default().entries;
        Some(entries.into_iter().filter(|(name, entry)| known.iter().any(|known| known.name == *name && known.digest == digest(entry))).map(|(name, _)| name).collect())
    }

    /// The command that puts `server` there by hand, where there is one.
    pub fn by_hand(&self, server: &Server, path: &Path) -> String {
        if self.agent != Agent::Codex {
            return String::new();
        }
        let entry = Ours::of(path).codex(server);
        let mut words: Vec<&str> = vec!["codex", "mcp", "add", &server.name];
        match (entry.str("command"), entry.str("url")) {
            (Some(command), _) => words.extend(["--", command].into_iter().chain(entry.arr("args").iter().filter_map(J::as_str))),
            (_, Some(url)) if server.values.is_empty() && !server.keyed() => words.extend(["--url", url]),
            // Nothing that may be a key is copied, or stands in a shell's
            // history.
            _ => return String::new(),
        }
        let usual = usual_home(self.agent).is_some_and(|usual| crate::agents::same(&usual, &self.home));
        let home = if usual { String::new() } else { format!("CODEX_HOME={} ", given::quoted(&self.home.to_string_lossy())) };
        home + &words.into_iter().map(given::quoted).collect::<Vec<_>>().join(" ")
    }

    /// What it has; none where there is no such file. Or what keeps it from
    /// being read, and so from being changed.
    fn read(&self) -> Result<Option<Standing>, String> {
        use std::os::unix::fs::PermissionsExt;
        let file = self.file();
        let text = match std::fs::read(&file) {
            Ok(bytes) => String::from_utf8(bytes).map_err(|_| "it is not text")?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound && !hooks::is_link(&file) => return Ok(None),
            Err(_) => return Err("Moonship may not read it".into()),
        };
        let read = match self.agent {
            Agent::Codex => read::toml_or_why(&text).map_err(|why| if why == read::Unread::Large { TOO_LARGE } else { "it does not read as TOML" }),
            _ if text.len() > read::LARGE => Err(TOO_LARGE),
            _ => read::json(&text).ok_or("it does not read as JSON"),
        };
        let entries = match read {
            Ok(read) => read.get(if self.agent == Agent::Codex { "mcp_servers" } else { "mcpServers" }).map(J::members).unwrap_or_default().to_vec(),
            // Antigravity begins with a file that has nothing in it.
            Err(_) if text.trim().is_empty() => Vec::new(),
            Err(way) => return Err(way.into()),
        };
        let mode = std::fs::metadata(&file).map_or(0o600, |meta| meta.permissions().mode() & 0o7777);
        Ok(Some(Standing { state: digest_of(&format!("{mode:o} {text}")), text, mode, entries }))
    }

    /// Looked at before the list is held: a program may be asked for its
    /// version, and a login shell for its variables. None where that does not
    /// answer: how it is to stand there is not known then.
    fn around(&self, list: &List, path: &Path, folder: Option<&Path>) -> Option<Around> {
        let agent = self.agent.name();
        let with_headers = list.servers.iter().any(|server| list.gives(server, agent, true) && server.is_address() && !server.values.is_empty());
        let mut around = Around { ours: Ours::of(path), old: false, projects: Vec::new() };
        if self.agent == Agent::Antigravity {
            if with_headers {
                environment::shell().ok()?;
            }
            return Some(around);
        }
        around.old = with_headers && !crate::codex::start::since(&self.asked().ok()?, TELLS_HEADERS);
        if list.servers.iter().any(|server| list.gives(server, agent, true)) {
            let project = |folder: &Path| (folder.file_name().unwrap_or_default().to_string_lossy().into_owned(), own::codexs_project(folder));
            around.projects = own::codex_trusts(&self.home).iter().map(PathBuf::as_path).chain(folder).map(project).filter(|(_, entries)| !entries.is_empty()).collect();
        }
        Some(around)
    }

    /// Codex's program, for what Moonship asks of it in this home. One that
    /// is not there is not named: Codex makes only the usual one.
    fn asked(&self) -> Result<Command, environment::Silent> {
        let home = self.home.is_dir().then(|| ("CODEX_HOME".to_owned(), self.home.to_string_lossy().into_owned()));
        crate::usage::command(&self.program, home.as_slice())
    }

    fn settle(&self, path: &Path, folder: Option<&Path>) {
        // After each change the list is gone over once more: what stands
        // there now is written down, and what changed meanwhile is done.
        for left in (0..4).rev() {
            let Ok(list) = super::read_at(path) else { return };
            let Some(around) = self.around(&list, path, folder) else { return };
            let standing = self.read();
            let Ok(plan) = super::update_at(path, |list| Ok(self.plan(list, &standing, &around))) else { return };
            if plan.is_empty() || left == 0 {
                return;
            }
            let why = match self.write(standing.ok().flatten().as_ref(), &plan, &around) {
                Ok(()) => continue,
                Err(Not::Moved) if left > 1 => continue,
                // The next start finds it as it was not when this was tried,
                // and so tries again.
                Err(Not::Moved) => format!("other programs kept saving it at the same time. Start {} again to try once more", self.agent.title()),
                Err(Not::Because(why)) => why,
            };
            let _ = super::update_at(path, |list| {
                self.refuse(list, plan.names(), &why, &plan.due);
                in_order(list);
                Ok(())
            });
            return;
        }
    }

    fn refuse(&self, list: &mut List, names: Vec<&str>, why: &str, due: &str) {
        list.refused.retain(|row| !(self.is(&row.agent, Path::new(&row.home)) && names.contains(&row.name.as_str())));
        list.refused.extend(names.into_iter().map(|name| Refused { agent: self.agent.name().into(), home: self.home.to_string_lossy().into_owned(), name: name.into(), why: why.into(), fixed: false, due: due.into() }));
    }

    /// Brings what `list` knows of this place to what stands there, and tells
    /// what is to change there.
    fn plan(&self, list: &mut List, standing: &Result<Option<Standing>, String>, around: &Around) -> Plan {
        let agent = self.agent.name();
        let here = |of: &str, home: &str| self.is(of, Path::new(home));
        // One whose server does not read now stays there as it is.
        let all = std::mem::take(&mut list.written);
        let (mut ours, others): (Vec<Written>, Vec<Written>) = all.into_iter().partition(|entry| here(&entry.agent, &entry.home) && !list.waits(&entry.name));
        let (refused, rest): (Vec<Refused>, Vec<Refused>) = std::mem::take(&mut list.refused).into_iter().partition(|row| here(&row.agent, &row.home));
        (list.written, list.refused) = (others, rest);
        let mut wanted: Vec<Server> = list.servers.iter().filter(|server| !self.left && list.gives(server, agent, true)).cloned().collect();
        let standing = match standing {
            Ok(standing) => standing,
            Err(why) => {
                let known = ours.iter().map(|entry| entry.name.as_str()).filter(|name| !wanted.iter().any(|server| server.name == *name));
                self.refuse(list, wanted.iter().map(|server| server.name.as_str()).chain(known).collect(), why, "read");
                list.written.append(&mut ours);
                in_order(list);
                return Plan::default();
            }
        };
        let entries = standing.as_ref().map_or(&[][..], |standing| &standing.entries);
        let there = |name: &str| entries.iter().find(|(known, _)| known == name).map(|(_, entry)| entry);
        // What stands just as Moonship would write it is Moonship's, also
        // where a person put it there by the line the page gave them.
        for server in &wanted {
            if let Some(entry) = there(&server.name)
                && around.entry(self.agent, server, Some(entry)).is_ok_and(|due| digest(&due) == digest(entry))
                && !ours.iter().any(|known| known.name == server.name && known.revision == server.revision && known.digest == digest(entry))
            {
                ours.retain(|known| known.name != server.name);
                ours.push(self.record(server, digest(entry)));
            }
        }
        // An entry that somebody took out stays out: of all of an agent's
        // lists it is turned off for the agent, of one of several there it is
        // known by a record without a digest.
        let mut out: Vec<String> = Vec::new();
        ours.retain(|known| match there(&known.name) {
            Some(entry) => digest(entry) == known.digest,
            None => {
                // With the whole file gone, or emptied, nobody took one out.
                if standing.as_ref().is_some_and(|standing| !standing.text.trim().is_empty()) && wanted.iter().any(|server| server.name == known.name) {
                    out.push(known.name.clone());
                }
                false
            }
        });
        for name in &out {
            let of_it = |entry: &Written| entry.agent == agent && entry.name == *name;
            if list.written.iter().any(|entry| of_it(entry) && !entry.digest.is_empty()) {
                ours.extend(wanted.iter().filter(|server| server.name == *name).map(|server| self.record(server, String::new())));
            } else {
                list.written.retain(|entry| !of_it(entry));
                let _ = list.switch(name, agent, false);
            }
        }
        wanted.retain(|server| !out.contains(&server.name));
        let is_ours = |name: &str| ours.iter().any(|known| known.name == name);
        let theirs: Vec<own::Theirs> = entries.iter().filter(|(name, _)| !is_ours(name)).map(|(name, entry)| own::theirs(name, entry)).collect();
        let (mut plan, mut stays) = (Plan::default(), Vec::new());
        // The agent's own server wins.
        for server in wanted.iter().filter(|server| !theirs.iter().any(|theirs| theirs.is(server))) {
            let instead = there(&server.name);
            match around.entry(self.agent, server, instead) {
                Ok(entry) if instead.is_none_or(|there| digest(there) != digest(&entry)) => {
                    let keyed = server.is_address() && (!server.values.is_empty() || server.keyed());
                    plan.put.push(Put { name: server.name.clone(), entry, instead: instead.cloned(), keyed });
                }
                Ok(_) => {}
                Err(cannot) => {
                    list.refused.push(Refused { agent: agent.into(), home: self.home.to_string_lossy().into_owned(), name: server.name.clone(), why: cannot.why, fixed: cannot.fixed, due: String::new() });
                    if cannot.fixed {
                        continue;
                    }
                }
            }
            stays.push(&server.name);
        }
        plan.take = ours.iter().map(|known| &known.name).filter(|name| there(name).is_some() && !stays.contains(name)).cloned().collect();
        list.written.append(&mut ours);
        if !plan.is_empty() {
            let put = plan.put.iter().map(|put| format!("{} {}", put.name, digest(&put.entry)));
            plan.due = digest_of(&put.chain(plan.take.iter().cloned()).chain(standing.as_ref().map(|standing| standing.state.clone())).collect::<Vec<_>>().join("\n"));
            list.refused.extend(refused.into_iter().filter(|row| row.due == plan.due));
        }
        in_order(list);
        plan
    }

    fn record(&self, server: &Server, digest: String) -> Written {
        Written { agent: self.agent.name().into(), home: self.home.to_string_lossy().into_owned(), name: server.name.clone(), revision: server.revision, digest }
    }

    /// Changes the list, which reads as `standing`, as `plan` says: all of
    /// that and nothing beside it, or nothing at all, and why.
    fn write(&self, standing: Option<&Standing>, plan: &Plan, around: &Around) -> Result<(), Not> {
        if around.ours.is_for_a_moment() {
            return Err("macOS runs Moonship from a copy until Moonship.app is in Applications".into());
        }
        // Codex puts another file in the place of one that nobody may write.
        if standing.is_some()
            && let Err(error) = std::fs::OpenOptions::new().append(true).open(self.file())
        {
            return Err(if error.kind() == std::io::ErrorKind::NotFound { Not::Moved } else { "Moonship may not write to it".into() });
        }
        if self.agent == Agent::Codex { self.has_codex_write(standing, plan) } else { self.write_text(standing, plan) }
    }

    fn write_text(&self, standing: Option<&Standing>, plan: &Plan) -> Result<(), Not> {
        use std::os::unix::fs::DirBuilderExt;
        let before = standing.map(|standing| standing.text.as_str());
        let new = before.is_none_or(|text| text.trim().is_empty());
        let mut text = with_entries(if new { "{}" } else { before.unwrap_or_default() }, plan).map_err(Not::Because)?;
        if new {
            text.push('\n');
        }
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&self.home).map_err(|_| "Moonship may not write to it")?;
        let keyed = plan.put.iter().any(|put| put.keyed);
        self.replace(before, &text, standing.filter(|_| !keyed).map_or(0o600, |standing| standing.mode))
    }

    /// Puts `text` in the list's place, for those that `mode` says, where it
    /// still reads as `before`.
    fn replace(&self, before: Option<&str>, text: &str, mode: u32) -> Result<(), Not> {
        let file = hooks::kept(&self.file()).map_err(|_| "it is a link that leads nowhere")?;
        match hooks::replace(&file, before, text, mode) {
            Ok(true) => Ok(()),
            Ok(false) => Err(Not::Moved),
            Err(_) => Err("Moonship may not write to it".into()),
        }
    }

    fn text(&self) -> Option<String> {
        std::fs::read_to_string(self.file()).ok()
    }

    /// Has Codex change its own list: the server that its conversations share,
    /// which reads it again then so that they have the change, or where none
    /// runs one for this alone. Neither starts a server that stands there.
    fn has_codex_write(&self, standing: Option<&Standing>, plan: &Plan) -> Result<(), Not> {
        let before = standing.map(|standing| standing.text.as_str());
        let (file, names) = (self.file(), plan.names());
        // Both would come out as something else than they are.
        if before.is_some_and(|text| text.contains('\r')) {
            return Err("it has the line ends of Windows, which Codex would change throughout".into());
        }
        if before.is_some_and(read::toml_in_braces) {
            return Err("its servers stand in one pair of braces, which Codex itself would break".into());
        }
        let runtime = crate::runtime::Runtime::locate();
        let silent = |_| Not::from("Codex did not answer");
        runtime.ensure_private().map_err(|_| "Moonship has no folder to ask Codex from")?;
        let mut command = self.asked().map_err(|_| "your login shell did not answer")?;
        let until = Instant::now() + LIMIT;
        crate::codex::start::shared(&mut command, &std::env::current_dir().unwrap_or_default());
        let mut codex = Codex::open(command, &runtime.dir, MOST, until, LIMIT).map_err(silent)?;
        // The version of what this file says, as Codex reads it: a profile
        // that Codex starts with has a file of its own above this one.
        let ours = |layer: &&J| layer.get("name").is_some_and(|name| name.str("type") == Some("user") && name.str("file").is_none_or(|of| crate::agents::same(Path::new(of), &file)));
        let version = |read: &J| read.arr("layers").iter().find(ours).and_then(|layer| layer.str("version")).map(str::to_owned);
        let reads = |id: u64, codex: &mut Codex| codex.ask(id, "config/read", Some(J::obj().with("includeLayers", true)), until, LIMIT);
        let read = reads(2, &mut codex).map_err(silent)?.map_err(|_| "Codex itself cannot read it")?;
        let mut change = J::obj().with("edits", edits(plan)).with("filePath", file.to_string_lossy().into_owned());
        // It is written only while it is as it was read; the text is looked
        // at after that, so that it is of no earlier state.
        if let Some(version) = version(&read) {
            change.set("expectedVersion", version);
        }
        if self.text().as_deref() != before {
            return Err(Not::Moved);
        }
        let answer = codex.ask(3, "config/batchWrite", Some(change), until, LIMIT);
        let answers = answer.is_ok();
        let written = answer.ok().and_then(Result::ok);
        let reads_now = written.as_ref().and_then(|_| reads(4, &mut codex).ok()?.ok());
        let after = self.text();
        if after.as_deref() == before {
            return Err(if answers { "Codex did not take the change" } else { "Codex did not answer" }.into());
        }
        // Where it refused to, another program had saved it since.
        let (Some(after), true) = (after, written.is_some() || !answers) else { return Err(Not::Moved) };
        let made = read::toml(&after).is_some_and(|there| {
            let there = |name: &str| there.get("mcp_servers").and_then(|servers| servers.get(name));
            plan.put.iter().all(|put| there(&put.name).is_some_and(|entry| digest(entry) == digest(&put.entry))) && plan.take.iter().all(|name| there(name).is_none())
        });
        let beside = |text: &str| read::toml_beside(text, &names).unwrap_or_default();
        let (theirs, now) = (beside(before.unwrap_or_default()), beside(&after));
        // Whether all of `these` lines are among `those`, in their order.
        let among = |these: &[String], those: &[String]| {
            let mut those = those.iter();
            these.iter().all(|line| those.any(|other| other == line))
        };
        if made && among(&theirs, &now) && (reads_now.is_some() || !answers) {
            // An error says no more than that one conversation began with the
            // earlier list, as the one that finds a title does.
            if matches!(codex, Codex::Shared(..)) {
                let _ = codex.ask(5, "config/mcpServer/reload", Some(J::obj()), until, LIMIT);
            }
            return Ok(());
        }
        // Codex made something else of it. That is taken back where it is
        // Codex's work alone: what another program saved right after it is
        // told by a setting or a comment that was in neither.
        let Some(written) = written else { return Err(Not::Moved) };
        let comments = |lines: &[String]| lines.iter().filter(|line| line.starts_with('#')).cloned().collect::<Vec<_>>();
        let same = written.str("version").is_some_and(|it| reads_now.as_ref().and_then(version).is_some_and(|now| now == it));
        if !(same && among(&comments(&now), &comments(&theirs)) || made && among(&now, &theirs)) {
            return Err(Not::Moved);
        }
        self.replace(Some(&after), before.unwrap_or_default(), standing.map_or(0o600, |standing| standing.mode))?;
        if before.is_none() && std::fs::metadata(&file).is_ok_and(|now| now.len() == 0) {
            let _ = std::fs::remove_file(&file);
        }
        Err("Codex would have changed more of it than its servers, so it is as it was".into())
    }
}

/// What stands written and refused in one order, whichever list was gone over
/// last: going over them again changes nothing.
fn in_order(list: &mut List) {
    list.written.sort_by(|one, other| (&one.agent, &one.home, &one.name).cmp(&(&other.agent, &other.home, &other.name)));
    list.refused.sort_by(|one, other| (&one.agent, &one.home, &one.name).cmp(&(&other.agent, &other.home, &other.name)));
}

/// What Codex is told of `plan`. Of an entry that stands there only what is
/// another: its person's answers for the tools stay with it.
fn edits(plan: &Plan) -> J {
    let edit = |path: String, value: J| J::obj().with("keyPath", path).with("value", value).with("mergeStrategy", "replace");
    let mut edits = Vec::new();
    for Put { name, entry, instead, .. } in &plan.put {
        let place = format!("mcp_servers.{name}");
        let Some(instead) = instead else {
            edits.push(edit(place, entry.clone()));
            continue;
        };
        let gone = instead.members().iter().map(|(key, _)| key).filter(|key| !["tools", "enabled"].contains(&key.as_str()) && entry.get(key).is_none());
        edits.extend(gone.map(|key| edit(format!("{place}.{key}"), J::Null)));
        let new = entry.members().iter().filter(|(key, value)| instead.get(key) != Some(value));
        edits.extend(new.map(|(key, value)| edit(format!("{place}.{key}"), value.clone())));
    }
    edits.extend(plan.take.iter().map(|name| edit(format!("mcp_servers.{name}"), J::Null)));
    J::Arr(edits)
}

/// `text`, which is JSON, with its `mcpServers` as `plan` says: every other
/// byte is as it was.
fn with_entries(text: &str, plan: &Plan) -> Result<String, String> {
    const PLAIN: &str = "it has a comment or a comma too many, which plain JSON has not";
    let mut text = text.to_owned();
    let unit = hooks::unit(&text);
    for name in &plan.take {
        let root = json::parse(&text).ok_or(PLAIN)?;
        let Some(servers) = root.get("mcpServers") else { continue };
        let json::Kind::Object(members) = &servers.kind else { continue };
        if let Some(at) = members.iter().position(|member| member.name == *name) {
            let place = hooks::place(servers, at);
            text.replace_range(place, "");
        }
    }
    // An entry over several lines, all but the first `at` a level.
    let lines = |entry: &J, at: &str| {
        let indented = |line: &str| {
            let depth = (line.len() - line.trim_start_matches(' ').len()) / 2;
            format!("{at}{}{}", unit.repeat(depth), &line[2 * depth..])
        };
        entry.pretty().lines().enumerate().map(|(k, line)| if k == 0 { line.to_owned() } else { indented(line) }).collect::<Vec<_>>().join("\n")
    };
    for Put { name, entry, .. } in &plan.put {
        let member = |at: &str| format!("{}: {}", json::quoted(name), lines(entry, at));
        let root = json::parse(&text).ok_or(PLAIN)?;
        let Some(servers) = root.get("mcpServers") else {
            if !matches!(root.kind, json::Kind::Object(_)) {
                return Err("it holds something else than settings".into());
            }
            text = hooks::appended(&text, &root, &unit, |at| format!("\"mcpServers\": {{\n{at}{unit}{}\n{at}}}", member(&format!("{at}{unit}"))));
            continue;
        };
        if !matches!(servers.kind, json::Kind::Object(_)) {
            return Err("its mcpServers are something else than servers by their names".into());
        }
        match servers.get(name) {
            Some(there) => {
                let entry = lines(entry, hooks::indentation(&text, there.start));
                text.replace_range(there.start..there.end, &entry);
            }
            None => text = hooks::appended(&text, servers, &unit, member),
        }
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::super::{Runs, read_at, update_at};
    use super::*;
    use crate::mcp_list::own::Theirs;

    /// A folder of the test's own with a list in it that has `servers`, all of
    /// them allowed into the agents' own lists.
    fn lab(servers: &[Server]) -> (PathBuf, PathBuf) {
        let mut seed = [0; 8];
        crate::sys::random(&mut seed).unwrap();
        let folder = std::env::temp_dir().canonicalize().unwrap().join(format!("moonship-written-{:016x}", u64::from_le_bytes(seed)));
        std::fs::create_dir(&folder).unwrap();
        let path = folder.join("mcp-servers");
        update_at(&path, |list| {
            servers.iter().try_for_each(|server| list.add(server.clone()))?;
            OWN.iter().try_for_each(|agent| list.answer(agent.name(), true, &[]))
        })
        .unwrap();
        (folder, path)
    }

    fn command(name: &str) -> Server {
        Server::new(name, Runs::Command(vec!["serve".into(), "--key".into(), "word-one".into()]))
    }

    fn address(name: &str, headers: &[(&str, &str)]) -> Server {
        let mut server = Server::new(name, Runs::Address(format!("https://{name}.example/mcp")));
        server.values = headers.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
        server
    }

    fn antigravity(folder: &Path) -> Place {
        Place { agent: Agent::Antigravity, home: folder.join(".gemini/config"), program: PathBuf::from("agy"), left: false }
    }

    fn there(place: &Place) -> Vec<Theirs> {
        place.read().unwrap().unwrap_or_default().entries.iter().map(|(name, entry)| own::theirs(name, entry)).collect()
    }

    fn names(place: &Place) -> String {
        there(place).iter().map(|theirs| theirs.name.as_str()).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn antigravitys_file_keeps_every_other_byte() {
        let (folder, path) = lab(&[command("memory"), address("linear", &[("Authorization", "Bearer value-one")])]);
        let place = antigravity(&folder);
        std::fs::create_dir_all(&place.home).unwrap();
        for text in [
            "{\n  \"mcpServers\": {\n    \"mine\": { \"command\": \"x\",   \"args\": [ ] }\n  }\n}\n",
            "{\r\n\t\"other\": [1,2 , 3],\r\n\t\"mcpServers\": {\r\n\t\t\"mine\": {\"serverUrl\": \"https://m.example\"}\r\n\t}, \"last\": \"\\u00e9 é\"\r\n}",
            "{\"mcpServers\":{\"mine\":{\"command\":\"x\"}},\"a\":{\"b\":null}}",
            "{\"mcpServers\":{}}",
            "  { \"theme\" : \"dark\" }  \n\n",
        ] {
            std::fs::write(place.file(), text).unwrap();
            settle(&path, std::slice::from_ref(&place), None, true);
            let now = std::fs::read_to_string(place.file()).unwrap();
            let read = json::parse(&now).unwrap_or_else(|| panic!("{now}"));
            for name in ["memory", "linear"] {
                assert!(read.get("mcpServers").unwrap().get(name).is_some(), "{now}");
            }
            // Whoever has a header's value there is its owner alone.
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(place.file()).unwrap().permissions().mode() & 0o777, 0o600);
            // Taken out one after the other, nothing is left of either.
            for name in ["linear", "memory"] {
                update_at(&path, |list| list.switch(name, "agy", false)).unwrap();
                settle(&path, std::slice::from_ref(&place), None, true);
            }
            let after = std::fs::read_to_string(place.file()).unwrap();
            let bare = |text: &str| text.replace("\"mcpServers\": {}", "").replace(char::is_whitespace, "").replace(",}", "}");
            if text.contains("mine") {
                assert_eq!(after, text)
            } else {
                assert_eq!(bare(&after), bare(text))
            }
            assert!(read_at(&path).unwrap().written.is_empty() && read_at(&path).unwrap().refused.is_empty());
            for name in ["linear", "memory"] {
                update_at(&path, |list| list.switch(name, "agy", true)).unwrap();
            }
        }
        // Where there was none, and one with nothing in it.
        for text in [None, Some(""), Some("\n")] {
            let _ = std::fs::remove_file(place.file());
            if let Some(text) = text {
                std::fs::write(place.file(), text).unwrap();
            }
            settle(&path, std::slice::from_ref(&place), None, true);
            assert_eq!(names(&place), "memory linear", "{text:?}");
            assert!(json::parse(&std::fs::read_to_string(place.file()).unwrap()).is_some());
        }
        // What does not read as plain JSON is left as it is, and says so.
        for (text, why) in [
            ("{ // mine\n  \"mcpServers\": {} }", "it has a comment or a comma too many, which plain JSON has not"),
            ("{\"mcpServers\": {,}", "it does not read as JSON"),
            ("[]", "it holds something else than settings"),
            ("{\"mcpServers\": []}", "its mcpServers are something else than servers by their names"),
        ] {
            std::fs::write(place.file(), text).unwrap();
            update_at(&path, |list| {
                list.written.clear();
                Ok(())
            })
            .unwrap();
            settle(&path, std::slice::from_ref(&place), None, true);
            assert_eq!(std::fs::read_to_string(place.file()).unwrap(), text);
            let refused = read_at(&path).unwrap().refused;
            assert_eq!(refused.iter().map(|row| (row.why.as_str(), row.fixed)).collect::<Vec<_>>(), [(why, false); 2], "{text}");
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// An agent keeps what it was given while that read: nothing says that it is
    /// not to have it.
    #[test]
    fn a_server_that_does_not_read_any_more_stays_in_an_agents_own_list() {
        let (folder, path) = lab(&[command("memory"), command("notes")]);
        let place = antigravity(&folder);
        let settle = || settle(&path, std::slice::from_ref(&place), None, false);
        settle();
        let held = std::fs::read_to_string(&path).unwrap();
        let words = held.find("\"command\": [").unwrap();
        let end = words + held[words..].find(']').unwrap() + 1;
        std::fs::write(&path, format!("{}\"command\": \"serve\"{}", &held[..words], &held[end..])).unwrap();
        let (waits, other) = (read_at(&path).unwrap().unread[0].name.clone(), read_at(&path).unwrap().servers[0].name.clone());
        update_at(&path, |list| list.switch(&other, "agy", false)).unwrap();
        settle();
        assert_eq!(names(&place), waits);
        // Taken out of the list it goes from there as well.
        update_at(&path, |list| list.remove(&waits)).unwrap();
        settle();
        assert_eq!((names(&place), read_at(&path).unwrap().written.len()), (String::new(), 0));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn an_entry_changed_by_hand_is_the_agents_own() {
        let (folder, path) = lab(&[command("memory"), command("notes"), command("files")]);
        let place = antigravity(&folder);
        let settle = || settle(&path, std::slice::from_ref(&place), None, false);
        settle();
        assert_eq!(names(&place), "memory notes files");
        let written = || read_at(&path).unwrap().written.iter().map(|entry| entry.name.clone()).collect::<Vec<_>>().join(" ");
        assert_eq!(written(), "files memory notes");
        let text = || std::fs::read_to_string(place.file()).unwrap();
        // Its words are the person's now: they stay, whatever the list says.
        let changed = text().replace("\"notes\",\n        \"1\"", "\"notes\",\n        \"1\",\n        \"--mine\"");
        assert_ne!(changed, text());
        std::fs::write(place.file(), &changed).unwrap();
        settle();
        assert_eq!((text(), written()), (changed.clone(), "files memory".into()));
        update_at(&path, |list| list.remove("notes")).unwrap();
        settle();
        assert_eq!(text(), changed);
        // One that somebody took out there is off for that agent, and does
        // not come back by itself.
        let root = J::parse(&text()).unwrap();
        let mut servers = root.get("mcpServers").unwrap().clone();
        servers.remove("files");
        std::fs::write(place.file(), J::obj().with("mcpServers", servers).pretty()).unwrap();
        settle();
        settle();
        assert_eq!((names(&place), written()), ("memory notes".into(), "memory".into()));
        assert!(!read_at(&path).unwrap().of("files").unwrap().is_on("agy"));
        // A press brings it back, and only its entry.
        update_at(&path, |list| list.switch("files", "agy", true)).unwrap();
        settle();
        assert_eq!((names(&place), written()), ("memory notes files".into(), "files memory".into()));
        // With the whole file gone nobody took one out.
        std::fs::remove_file(place.file()).unwrap();
        settle();
        assert_eq!((names(&place), written()), ("memory files".into(), "files memory".into()));
        // A server of the person's under the same address takes the place of
        // Moonship's entry.
        update_at(&path, |list| list.add(address("linear", &[]))).unwrap();
        settle();
        assert_eq!(names(&place), "memory files linear");
        std::fs::write(place.file(), text().replacen("\"memory\"", "\"mine\": { \"serverUrl\": \"https://LINEAR.example/mcp/\" },\n    \"memory\"", 1)).unwrap();
        settle();
        assert_eq!((names(&place), written()), ("mine memory files".into(), "files memory".into()));
        // Where no profile has it any more, what Moonship wrote goes, and what
        // is the person's stays.
        settle_left(&path, &place);
        assert_eq!((names(&place), written()), ("mine".into(), String::new()));
        assert!(read_at(&path).unwrap().of("memory").unwrap().is_on("agy"));
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// A key may stand in an address as well: a file that others may read is
    /// its owner's alone from then on.
    #[test]
    fn a_file_with_a_key_in_it_is_for_its_owner_alone() {
        use std::os::unix::fs::PermissionsExt;
        let at = |url: &str| {
            let mut server = address("linear", &[]);
            server.runs = Runs::Address(url.into());
            server
        };
        for (server, mode) in [(at("https://linear.example/mcp?api_key=word-one"), 0o600), (address("linear", &[("X-Team", "one")]), 0o600), (at("https://linear.example/mcp"), 0o644), (command("linear"), 0o644)] {
            let (folder, path) = lab(std::slice::from_ref(&server));
            let place = antigravity(&folder);
            std::fs::create_dir_all(&place.home).unwrap();
            std::fs::write(place.file(), "{}\n").unwrap();
            std::fs::set_permissions(place.file(), std::fs::Permissions::from_mode(0o644)).unwrap();
            settle(&path, std::slice::from_ref(&place), None, true);
            assert_eq!(names(&place), "linear");
            assert_eq!(std::fs::metadata(place.file()).unwrap().permissions().mode() & 0o777, mode, "{server:?}");
            std::fs::remove_dir_all(folder).unwrap();
        }
    }

    /// What somebody saves between the look at it and the change is theirs.
    #[test]
    fn a_file_saved_at_that_very_moment_is_not_written_over() {
        let (folder, path) = lab(&[command("memory")]);
        let place = antigravity(&folder);
        std::fs::create_dir_all(&place.home).unwrap();
        std::fs::write(place.file(), "{}\n").unwrap();
        let list = read_at(&path).unwrap();
        let (standing, around) = (place.read(), place.around(&list, &path, None).unwrap());
        let plan = place.plan(&mut list.clone(), &standing, &around);
        assert_eq!(plan.names(), ["memory"]);
        for saved in [Some("{\"theme\": \"dark\"}\n"), None] {
            match saved {
                Some(text) => std::fs::write(place.file(), text).unwrap(),
                None => std::fs::remove_file(place.file()).unwrap(),
            }
            assert_eq!(place.write(standing.as_ref().unwrap().as_ref(), &plan, &around), Err(Not::Moved));
            assert_eq!(std::fs::read_to_string(place.file()).ok().as_deref(), saved);
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    fn settle_left(path: &Path, place: &Place) {
        settle(path, &[Place { left: true, ..place.clone() }], None, false);
    }

    #[test]
    fn what_an_agent_keeps_with_an_entry_is_no_change_of_it() {
        let entry = |text: &str| digest(&J::parse(text).unwrap());
        let one = entry(r#"{"command":"x","args":["mcp","run"]}"#);
        assert_eq!(one, entry(r#"{"args":["mcp","run"],"command":"x","enabled":true,"tools":{"look":{"approval_mode":"approve"}}}"#));
        assert_ne!(one, entry(r#"{"command":"x","args":["mcp","run"],"enabled":false}"#));
        assert_ne!(one, entry(r#"{"command":"x","args":["run","mcp"]}"#));
        // A change of it names its keys alone, and what Codex keeps there of
        // its person's answers stays.
        let instead = J::parse(r#"{"command":"x","args":["1"],"tools":{"look":{}}}"#);
        let put = |entry: &str| edits(&Plan { put: vec![Put { name: "a-b".into(), entry: J::parse(entry).unwrap(), instead: instead.clone(), keyed: false }], ..Plan::default() }).text();
        assert_eq!(put(r#"{"command":"x","args":["2"]}"#), r#"[{"keyPath":"mcp_servers.a-b.args","value":["2"],"mergeStrategy":"replace"}]"#);
        assert!(put(r#"{"url":"https://a.example"}"#).starts_with(r#"[{"keyPath":"mcp_servers.a-b.command","value":null,"mergeStrategy":"replace"},{"keyPath":"mcp_servers.a-b.args","value":null"#));
    }
}

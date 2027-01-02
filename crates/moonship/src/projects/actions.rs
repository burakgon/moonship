//! A project's actions: Dev, Test, Lint, Build and the person's own, each a
//! name and a command that runs in a Terminal tab of a workspace, named
//! after it. They are the project's, kept on the computer that has its
//! folder beside its setup and used by every workspace of it; those a
//! person keeps in the repository are in `.moonship/actions.json` of its
//! main checkout, which every clone then offers.
//!
//! Moonship proposes them from what the project's own files say, never
//! invents one, and keeps none before a person ticked it. A press runs one;
//! what runs by itself, when a workspace is made or before it is deleted,
//! runs only where a person said so: their own words, or a tick kept with
//! the SHA-256 of what the repository said, gone once it says otherwise,
//! as a setup's is.

use super::repositories::{follow, holds};
use super::small;
use crate::json::{self, Kind, Value, quoted};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The file in a repository that holds the actions kept there.
pub const FILE: &str = ".moonship/actions.json";
/// The most actions a project has, of its own and the repository's each.
pub const MOST: usize = 50;
/// The longest name, in characters.
pub const NAME_MOST: usize = 40;
/// The keys an action can have: commands 214 to 222 run them.
pub const KEYS: u8 = 9;
/// The icons an action is drawn with, the first the one it has by itself.
pub const ICONS: [&str; 6] = ["play", "test", "lint", "build", "configure", "debug"];
/// The most of a file read to propose from or to read the repository's.
const READ_MOST: usize = 256 << 10;
/// The most proposals of one project.
const PROPOSED_MOST: usize = 40;
/// What the setup is called among them, and its id.
pub const SETUP: &str = "setup";

/// When an action runs by itself, besides a press.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum When {
    #[default]
    Pressed,
    /// In a tab of its own as soon as a workspace is made, beside its agent.
    Made,
    /// In the workspace's folder before it is deleted; a failure keeps it.
    Deleting,
}

impl When {
    pub fn word(self) -> &'static str {
        match self {
            When::Pressed => "",
            When::Made => "made",
            When::Deleting => "deleting",
        }
    }

    pub fn of(word: &str) -> Option<When> {
        match word {
            "" | "never" | "pressed" => Some(When::Pressed),
            "made" => Some(When::Made),
            "deleting" => Some(When::Deleting),
            _ => None,
        }
    }
}

/// One action as it is written.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Action {
    pub name: String,
    pub command: String,
    /// One of [`ICONS`].
    pub icon: String,
    /// 1 to [`KEYS`], or 0 for none.
    pub key: u8,
    /// Its address opens in the browser once it prints one.
    pub opens: bool,
    pub when: When,
}

/// Where an action comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The person's own, on this computer.
    Own,
    /// In the repository's file.
    Repository,
    /// The project's setup, as `projects setup` keeps it.
    Setup,
}

impl Source {
    fn word(self) -> &'static str {
        match self {
            Source::Own => "own",
            Source::Repository => "repository",
            Source::Setup => "setup",
        }
    }
}

/// An action of a project as its list says it.
#[derive(Debug, Clone, PartialEq)]
pub struct Listed {
    pub id: String,
    pub action: Action,
    pub source: Source,
    /// Whether it runs when its moment comes: one's own always, the
    /// repository's once a person said so, the setup once it is ticked.
    pub on: bool,
    /// The file it was proposed from; for the setup, what `projects setup`
    /// says.
    pub from: String,
    /// A repository's key the person has not yet seen on the Actions
    /// sheet: it runs nothing until they have.
    pub unseen: bool,
}

/// What a project's file proposes.
#[derive(Debug, Clone, PartialEq)]
pub struct Proposal {
    pub action: Action,
    pub from: String,
}

fn hex(bytes: &[u8]) -> String {
    crate::sys::sha256(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// What a person said yes to of a repository's action: its name, command
/// and moment.
fn consent(action: &Action) -> String {
    hex(format!("{}\0{}\0{}", action.name, action.command, action.when.word()).as_bytes())
}

/// What a person saw of a repository's key: which action it runs.
fn key_mark(action: &Action) -> String {
    hex(format!("key\0{}\0{}", action.name, action.key).as_bytes())
}

/// A name a person can read in one line.
pub fn valid_name(name: &str) -> bool {
    let name_ok = !name.is_empty() && name.trim() == name && name.chars().count() <= NAME_MOST;
    name_ok && !name.chars().any(|c| c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
}

/// A command as it can be kept: not empty, not too long, text.
pub fn valid_command(command: &str) -> bool {
    !command.trim().is_empty() && command.len() <= super::setup::COMMAND_MOST && !command.contains('\0')
}

/// The word a name goes by: `dev` of "Dev", `test-unit` of "Test: unit".
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-');
    if out.is_empty() { "action".into() } else { out.chars().take(32).collect() }
}

impl Action {
    /// Of an object of the repository's file or of the saved ones; one that
    /// cannot be kept as it is, is none.
    fn read(body: &str, value: &Value) -> Option<Action> {
        let name = value.get("name")?.as_str()?.trim().to_owned();
        let command = value.get("command")?.as_str()?.trim().to_owned();
        if !valid_name(&name) || !valid_command(&command) {
            return None;
        }
        let icon = value.get("icon").and_then(Value::as_str).filter(|icon| ICONS.contains(icon)).unwrap_or(ICONS[0]).to_owned();
        let key = value
            .get("key")
            .filter(|v| matches!(v.kind, Kind::Number))
            .and_then(|v| body.get(v.start..v.end)?.parse::<u8>().ok())
            .filter(|key| (1..=KEYS).contains(key))
            .unwrap_or(0);
        let opens = value.get("opens").is_some_and(|v| matches!(v.kind, Kind::Bool) && body.get(v.start..v.end) == Some("true"));
        let when = value.get("when").and_then(Value::as_str).and_then(When::of).unwrap_or_default();
        Some(Action { name, command, icon, key, opens, when })
    }

    /// As the files write it, with the fields it has.
    pub fn json(&self) -> String {
        let mut out = format!(r#"{{"name":{},"command":{},"icon":{}"#, quoted(&self.name), quoted(&self.command), quoted(&self.icon));
        if self.key > 0 {
            out += &format!(r#","key":{}"#, self.key);
        }
        if self.opens {
            out += r#","opens":true"#;
        }
        if self.when != When::Pressed {
            out += &format!(r#","when":"{}""#, self.when.word());
        }
        out.push('}');
        out
    }
}

impl Listed {
    pub fn json(&self) -> String {
        let action = self.action.json();
        let mut out = format!(r#"{{"id":{},{}"#, quoted(&self.id), &action[1..action.len() - 1]);
        out += &format!(r#","source":"{}","on":{}"#, self.source.word(), self.on);
        if !self.from.is_empty() {
            out += &format!(r#","from":{}"#, quoted(&self.from));
        }
        // What the sheet shows of a repository's action, for a press to
        // say it is what it allows; and a key yet to be seen.
        if self.source == Source::Repository {
            out += &format!(r#","hash":"{}""#, consent(&self.action));
            if self.unseen {
                out += &format!(r#","unseen":"{}""#, key_mark(&self.action));
            }
        }
        out.push('}');
        out
    }
}

impl Proposal {
    pub fn json(&self) -> String {
        let action = self.action.json();
        format!(r#"{{"id":{},{},"from":{}}}"#, quoted(&slug(&self.action.name)), &action[1..action.len() - 1], quoted(&self.from))
    }
}

/// What a person keeps of a project on this computer.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Kept {
    pub actions: Vec<Action>,
    /// The consents to the repository's actions' moments.
    pub allowed: Vec<String>,
    /// The id of the action run last, for the bar's button.
    pub last: String,
    /// The repository's keys the person has seen, by [`key_mark`].
    pub seen: Vec<String>,
    /// The programs of the repository's own Git settings a person allowed
    /// to run, newest first: each set by its fingerprint, and the settings
    /// themselves, so that a set that changed shows what changed.
    pub programs: Vec<Programs>,
}

/// One set of a repository's own Git settings that run programs, as a
/// person allowed it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Programs {
    pub hash: String,
    pub set: Vec<(String, String)>,
}

/// How many sets of a project are kept, and how many settings a set has.
const PROGRAMS_KEPT: usize = 8;
const PROGRAMS_SET: usize = 256;

/// The file the saved actions and what was allowed are in, beside the
/// projects' own.
pub(super) const KEPT: &str = ".actions";

/// Where that is.
pub fn store_path() -> Option<PathBuf> {
    small::store(KEPT).map(|store| store.path().to_owned())
}

fn change_kept<T>(moved: small::Moved, with: impl FnMut(&mut BTreeMap<String, Kept>) -> Result<T, String>) -> Result<T, String> {
    small::change(KEPT, moved, decode, encode, with)
}

/// The sets of a repository's own Git settings that a person allowed to
/// run programs, newest first, of the project `root`.
pub fn allowed_programs(root: &str) -> Vec<Programs> {
    load().remove(root).map(|kept| kept.programs).unwrap_or_default()
}

/// Keeps that a person allowed the set `hash` of the project `root`'s own
/// Git settings, which are `set`, to run programs. Only a person allows:
/// the caller has looked at who asks.
pub fn allow_programs(root: &str, hash: &str, set: Vec<(String, String)>) -> Result<(), String> {
    let allowed = Programs { hash: hash.to_owned(), set: set.into_iter().take(PROGRAMS_SET).collect() };
    change_kept(None, |all| {
        let kept = all.entry(root.to_owned()).or_default();
        kept.programs.retain(|p| p.hash != hash);
        kept.programs.insert(0, allowed.clone());
        kept.programs.truncate(PROGRAMS_KEPT);
        Ok(())
    })
}

/// Forgets every set of a repository's own Git settings that a person
/// allowed to run programs, of the project `root`: they are asked for
/// again, and run nothing until then.
pub fn forget_programs(root: &str) -> Result<(), String> {
    change_kept(None, |all| {
        if let Some(kept) = all.get_mut(root) {
            kept.programs.clear();
        }
        Ok(())
    })
}

/// The folder of the project at `from` is at `to` now, and so are those in
/// it: what was said there since comes first. What a person allowed goes along
/// only where that is `surely` the folder they allowed it for.
pub(super) fn moved(from: &str, to: &str, surely: bool) -> Result<(), String> {
    change_kept(Some((from, to)), |all| {
        let (came, own): (BTreeMap<_, _>, BTreeMap<_, _>) = std::mem::take(all).into_iter().partition(|(root, _)| holds(from, root));
        *all = own;
        for (mut root, kept) in came {
            follow(&mut root, from, to);
            all.entry(root).or_default().join(kept, surely);
        }
        Ok(())
    })
}

/// Everything kept on this computer, by the project's root.
pub fn load() -> BTreeMap<String, Kept> {
    decode(&small::load(KEPT))
}

impl Kept {
    /// Takes in what was kept under another name of the same project.
    fn join(&mut self, came: Kept, allowed: bool) {
        let new = came.actions.into_iter().filter(|action| !self.actions.iter().any(|own| own.name.eq_ignore_ascii_case(&action.name))).collect::<Vec<_>>();
        self.actions.extend(new);
        self.actions.truncate(MOST);
        if self.last.is_empty() {
            self.last = came.last;
        }
        if allowed {
            for (own, came) in [(&mut self.allowed, came.allowed), (&mut self.seen, came.seen)] {
                let new = came.into_iter().filter(|hash| !own.contains(hash)).collect::<Vec<_>>();
                own.extend(new);
            }
            let new = came.programs.into_iter().filter(|set| !self.programs.iter().any(|own| own.hash == set.hash)).collect::<Vec<_>>();
            self.programs.extend(new);
            self.programs.truncate(PROGRAMS_KEPT);
        }
    }
}

fn decode(body: &str) -> BTreeMap<String, Kept> {
    let mut out = BTreeMap::new();
    let Some(value) = json::parse(body) else { return out };
    let Some(Value { kind: Kind::Object(members), .. }) = value.get("projects") else { return out };
    for member in members {
        let project = &member.value;
        let mut kept = Kept::default();
        if let Some(Value { kind: Kind::Array(items), .. }) = project.get("actions") {
            for item in items.iter().take(MOST) {
                if let Some(action) = Action::read(body, item)
                    && !kept.actions.iter().any(|a| a.name.eq_ignore_ascii_case(&action.name))
                {
                    kept.actions.push(action);
                }
            }
        }
        let hashes = |name: &str| match project.get(name) {
            Some(Value { kind: Kind::Array(items), .. }) => items.iter().filter_map(Value::as_str).filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit())).map(str::to_owned).take(4 * MOST).collect(),
            _ => vec![],
        };
        kept.allowed = hashes("allowed");
        kept.seen = hashes("seen");
        kept.last = project.get("last").and_then(Value::as_str).filter(|id| id.len() <= 64).unwrap_or_default().to_owned();
        if let Some(Value { kind: Kind::Array(items), .. }) = project.get("programs") {
            for item in items.iter().take(PROGRAMS_KEPT) {
                let Some(hash) = item.get("hash").and_then(Value::as_str).filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit())) else { continue };
                let mut set = Vec::new();
                if let Some(Value { kind: Kind::Array(pairs), .. }) = item.get("set") {
                    for pair in pairs.iter().take(PROGRAMS_SET) {
                        if let Value { kind: Kind::Array(two), .. } = pair
                            && let [key, value] = two.as_slice()
                            && let (Some(key), Some(value)) = (key.as_str(), value.as_str())
                        {
                            set.push((key.to_owned(), value.to_owned()));
                        }
                    }
                }
                kept.programs.push(Programs { hash: hash.to_owned(), set });
            }
        }
        out.insert(member.name.clone(), kept);
    }
    out
}

fn encode(all: &BTreeMap<String, Kept>) -> String {
    let rows: Vec<String> = all
        .iter()
        .map(|(root, kept)| {
            let actions: Vec<String> = kept.actions.iter().map(Action::json).collect();
            let allowed: Vec<String> = kept.allowed.iter().map(|h| quoted(h)).collect();
            let seen: Vec<String> = kept.seen.iter().map(|h| quoted(h)).collect();
            // Since 0.29: the programs of the repository's own Git
            // settings that were allowed, after what was there before.
            let programs: Vec<String> = kept
                .programs
                .iter()
                .map(|p| {
                    let set: Vec<String> = p.set.iter().map(|(key, value)| format!("[{},{}]", quoted(key), quoted(value))).collect();
                    format!(r#"{{"hash":{},"set":[{}]}}"#, quoted(&p.hash), set.join(","))
                })
                .collect();
            let programs = if programs.is_empty() { String::new() } else { format!(r#","programs":[{}]"#, programs.join(",")) };
            format!(
                r#"{}:{{"actions":[{}],"allowed":[{}],"last":{},"seen":[{}]{programs}}}"#,
                quoted(root),
                actions.join(","),
                allowed.join(","),
                quoted(&kept.last),
                seen.join(",")
            )
        })
        .collect();
    format!("{{\"version\":1,\"projects\":{{{}}}}}\n", rows.join(","))
}

/// A file of the project's main checkout, if it is a plain file of a size
/// to read: never through a link.
fn read(root: &Path, name: &str) -> Option<String> {
    let mut at = root.to_path_buf();
    for part in name.split('/') {
        at.push(part);
        let meta = std::fs::symlink_metadata(&at).ok()?;
        if meta.file_type().is_symlink() {
            return None;
        }
    }
    let meta = std::fs::metadata(&at).ok()?;
    if !meta.is_file() || meta.len() as usize > READ_MOST {
        return None;
    }
    std::fs::read_to_string(at).ok()
}

/// One action of the repository's file, with the text it was written as,
/// so that writing the file anew keeps what Moonship does not read.
#[derive(Debug, Clone)]
struct Shared {
    action: Action,
    text: String,
}

/// The actions the repository's file holds, in its order: none where it
/// is not there or not read cleanly.
fn shared(root: &Path) -> Vec<Shared> {
    read(root, FILE).map(|body| shared_of(&body)).unwrap_or_default()
}

/// Whether the repository's file is there but cannot be read as a list
/// of actions: Moonship then writes nothing over it and says so.
fn broken(root: &Path) -> bool {
    broken_of(root, read(root, FILE).as_deref())
}

/// The same, of what was read of it.
fn broken_of(root: &Path, body: Option<&str>) -> bool {
    let list = |body: &str| matches!(json::parse(body).and_then(|v| v.get("actions").map(|a| matches!(a.kind, Kind::Array(_)))), Some(true));
    std::fs::symlink_metadata(root.join(FILE)).is_ok() && !body.is_some_and(list)
}

fn shared_of(body: &str) -> Vec<Shared> {
    entries(body).into_iter().filter_map(|(at, action)| Some(Shared { action: action?, text: body.get(at)?.to_owned() })).collect()
}

/// Each entry of the repository's list, where it is in the file, with the
/// action this version reads of it: none of one it leaves, which cannot be
/// read, has a name an entry before it has, or comes after the first
/// [`MOST`].
fn entries(body: &str) -> Vec<(std::ops::Range<usize>, Option<Action>)> {
    let Some(value) = json::parse(body) else { return vec![] };
    let Some(Value { kind: Kind::Array(items), .. }) = value.get("actions") else { return vec![] };
    let mut names: Vec<String> = vec![];
    let mut out = vec![];
    for (at, item) in items.iter().enumerate() {
        let action = Action::read(body, item).filter(|action| at < MOST && !names.iter().any(|name| name.eq_ignore_ascii_case(&action.name)));
        names.extend(action.as_ref().map(|action| action.name.clone()));
        out.push((item.start..item.end, action));
    }
    out
}

/// Writes the repository's file anew with `actions`: those it held as
/// they were written, the rest as Moonship writes them. What this version
/// does not read stays as it was: entries it leaves, each after the one it
/// followed, and the rest of the file round the list. The file goes where
/// nothing else is left in it.
fn write_shared(root: &Path, body: Option<&str>, actions: &[Action]) -> Result<(), String> {
    let folder = root.join(".moonship");
    let file = root.join(FILE);
    for at in [&folder, &file] {
        if std::fs::symlink_metadata(at).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(format!("{} is a link: Moonship writes no file through it.", at.display()));
        }
    }
    let body = body.unwrap_or_default();
    let entries = entries(body);
    // Each left entry, after how many read ones it came.
    let mut left: Vec<(usize, &str)> = vec![];
    let mut old: Vec<Shared> = vec![];
    for (at, action) in entries {
        let text = body.get(at).unwrap_or_default().trim();
        match action {
            Some(action) => old.push(Shared { action, text: text.to_owned() }),
            None => left.push((old.len(), text)),
        }
    }
    let value = json::parse(body);
    let list = value.as_ref().and_then(|v| v.get("actions")).filter(|list| matches!(list.kind, Kind::Array(_)));
    let more = matches!(value.as_ref().map(|v| &v.kind), Some(Kind::Object(members)) if members.iter().any(|m| !matches!(m.name.as_str(), "version" | "actions")));
    if actions.is_empty() && left.is_empty() && !more {
        if file.exists() {
            std::fs::remove_file(&file).map_err(|e| format!("Could not take {FILE} away: {e}"))?;
            // The folder goes too where nothing else is in it.
            let _ = std::fs::remove_dir(&folder);
        }
        return Ok(());
    }
    let mut rows: Vec<String> = vec![];
    let lefts = |rows: &mut Vec<String>, after: &dyn Fn(usize) -> bool| rows.extend(left.iter().filter(|(n, _)| after(*n)).map(|(_, text)| format!("    {text}")));
    for (at, action) in actions.iter().enumerate() {
        lefts(&mut rows, &|n| n == at);
        rows.push(match old.iter().find(|s| s.action == *action) {
            Some(s) => format!("    {}", s.text),
            None => format!("    {}", action.json()),
        });
    }
    lefts(&mut rows, &|n| n >= actions.len());
    let array = if rows.is_empty() { "[]".to_owned() } else { format!("[\n{}\n  ]", rows.join(",\n")) };
    let text = match list.and_then(|list| Some((body.get(..list.start)?, body.get(list.end..)?))) {
        Some((before, after)) => format!("{before}{array}{after}"),
        None => format!("{{\n  \"version\": 1,\n  \"actions\": {array}\n}}\n"),
    };
    std::fs::create_dir_all(&folder).map_err(|e| format!("Could not make {}: {e}", folder.display()))?;
    let (partial, mut written) = partial(&folder).map_err(|e| format!("Could not write {FILE}: {e}"))?;
    let wrote = std::io::Write::write_all(&mut written, text.as_bytes()).and_then(|()| crate::restore::place(&partial, &file));
    wrote.map_err(|e| {
        let _ = std::fs::remove_file(&partial);
        format!("Could not write {FILE}: {e}")
    })
}

/// A new file beside the repository's to write it in first: never one that
/// stands there, so never through a link a repository holds in its place.
/// What an earlier Moonship that stopped left there is a plain file, and
/// goes first.
fn partial(folder: &Path) -> std::io::Result<(PathBuf, std::fs::File)> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut failed = std::io::Error::other("no name is free");
    for n in 0..4 {
        let at = folder.join(format!(".actions.json.{}{}", std::process::id(), if n == 0 { String::new() } else { format!("-{n}") }));
        if std::fs::symlink_metadata(&at).is_ok_and(|meta| meta.file_type().is_file()) {
            let _ = std::fs::remove_file(&at);
        }
        match std::fs::OpenOptions::new().write(true).create_new(true).mode(0o666).open(&at) {
            Ok(file) => return Ok((at, file)),
            Err(e) => failed = e,
        }
    }
    Err(failed)
}

/// Every action of the project at `root`: its setup first, then the
/// repository's, one of the person's own in the place of one of the same
/// name, then the rest of their own. Each with an id of its own.
pub fn list(root: &str, kept: Option<&Kept>) -> Vec<Listed> {
    list_with(root, kept, &super::setup::load())
}

/// The same, with the setups saved on this computer read already.
pub fn list_with(root: &str, kept: Option<&Kept>, setups: &BTreeMap<String, super::setup::Saved>) -> Vec<Listed> {
    list_of(root, kept, setups, shared(Path::new(root)))
}

/// The same, with the repository's file read already.
fn list_of(root: &str, kept: Option<&Kept>, setups: &BTreeMap<String, super::setup::Saved>, repository: Vec<Shared>) -> Vec<Listed> {
    let mut out: Vec<Listed> = vec![];
    if let Some(state) = super::setup::state(root, setups.get(root)) {
        let action = Action { name: "Setup".into(), command: state.command, icon: "configure".into(), key: 0, opens: false, when: When::Made };
        out.push(Listed { id: SETUP.into(), action, source: Source::Setup, on: state.on, from: state.from, unseen: false });
    }
    let empty = Kept::default();
    let kept = kept.unwrap_or(&empty);
    let mut own: Vec<&Action> = kept.actions.iter().collect();
    for s in repository {
        let at = own.iter().position(|a| a.name.eq_ignore_ascii_case(&s.action.name));
        let (action, source, on, unseen) = match at {
            Some(at) => (own.remove(at).clone(), Source::Own, true, false),
            None => {
                let on = s.action.when == When::Pressed || kept.allowed.contains(&consent(&s.action));
                let unseen = s.action.key > 0 && !kept.seen.contains(&key_mark(&s.action));
                (s.action, Source::Repository, on, unseen)
            }
        };
        out.push(Listed { id: String::new(), action, source, on, from: String::new(), unseen });
    }
    out.extend(own.into_iter().map(|action| Listed { id: String::new(), action: action.clone(), source: Source::Own, on: true, from: String::new(), unseen: false }));
    // Each its own word: the setup's is kept for it.
    let mut used: Vec<String> = out.iter().filter(|l| l.source == Source::Setup).map(|l| l.id.clone()).collect();
    for listed in out.iter_mut().filter(|l| l.source != Source::Setup) {
        let base = slug(&listed.action.name);
        let mut id = base.clone();
        let mut n = 2;
        while used.contains(&id) {
            id = format!("{base}-{n}");
            n += 1;
        }
        used.push(id.clone());
        listed.id = id;
    }
    out
}

/// The main checkout of the repository that a folder on this computer is a
/// checkout of: what is kept for a repository, and not for a project, is
/// kept by it.
pub fn root_of(folder: &str) -> String {
    super::checkout::describe(folder).map_or_else(|| folder.trim_end_matches('/').to_owned(), |(root, _)| root)
}

/// The folder of the project that a folder on this computer is of, whose
/// actions these are.
pub fn project_of(folder: &str) -> String {
    super::repositories::root_of(folder).unwrap_or_else(|| folder.trim_end_matches('/').to_owned())
}

/// The actions that test or check the project of `folder`, by the sign each
/// has: its name, its command and what that looks at. For what ran in a turn
/// of a chat (`chat::ran`).
pub fn checks(folder: &str) -> Vec<(String, String, crate::chat::ran::Kind)> {
    let root = project_of(folder);
    let all = load();
    let kind = |action: &Action| crate::chat::ran::kind_of(&action.name, &action.icon);
    list(&root, all.get(&root)).into_iter().filter(|listed| listed.source != Source::Setup).filter_map(|Listed { action, .. }| Some((action.name.clone(), action.command.clone(), kind(&action)?))).collect()
}

/// Whether the project of `folder` has tests, as far as its own files say.
pub fn proposes_tests(folder: &str) -> bool {
    !folder.is_empty() && propose(Path::new(&project_of(folder))).iter().any(|proposal| proposal.action.icon == "test")
}

/// What the list of a project's own folder says of its actions, for the
/// projects' list: empty where it has none.
pub fn row(root: &str, all: &BTreeMap<String, Kept>, setups: &BTreeMap<String, super::setup::Saved>) -> String {
    let listed = list_with(root, all.get(root), setups);
    if listed.is_empty() {
        return String::new();
    }
    let last = all.get(root).map(|k| k.last.as_str()).unwrap_or_default();
    let items: Vec<String> = listed.iter().map(Listed::json).collect();
    format!(r#","actions":{{"list":[{}],"last":{}}}"#, items.join(","), quoted(last))
}

/// The answer of `projects actions FOLDER`: its actions, the one run last,
/// what its files propose that is not among them, and where the shared
/// ones are kept.
pub fn answer(root: &str) -> String {
    let all = load();
    let listed = list(root, all.get(root));
    let proposed: Vec<String> = propose(Path::new(root))
        .into_iter()
        .filter(|p| !listed.iter().any(|l| l.action.name.eq_ignore_ascii_case(&p.action.name) || l.action.command == p.action.command))
        .map(|p| p.json())
        .collect();
    let items: Vec<String> = listed.iter().map(Listed::json).collect();
    let last = all.get(root).map(|k| k.last.as_str()).unwrap_or_default();
    format!(
        r#"{{"version":1,"root":{},"actions":[{}],"last":{},"proposed":[{}],"file":{}{}}}"#,
        quoted(root),
        items.join(","),
        quoted(last),
        proposed.join(","),
        quoted(FILE),
        if broken(Path::new(root)) { r#","broken":true"# } else { "" }
    )
}

/// Whether a change surely needs a person: what runs by itself is only
/// theirs to set, as a setup is. `change` looks again at what it changes.
pub fn needs_person(args: &[&str]) -> bool {
    match args {
        ["allow" | "deny" | "seen", ..] => true,
        ["add" | "edit", rest @ ..] => rest.windows(2).any(|w| w[0] == "--when" && w[1] != "never"),
        _ => false,
    }
}

/// What only a person does to actions, as a refusal names it.
pub const CANNOT: &str = "set what runs by itself";

/// What a program in a Terminal is told when it would set what runs by
/// itself, as another computer marked its request.
pub const PERSON: &str = "Moonship cannot tell a person from a program inside a Terminal, so nothing there can set what runs by itself. Use the App, or a shell outside Moonship.";

/// The word after the folder that says a change of actions comes from a
/// program, as a Bridge marks it on the way to another computer.
pub const BY_PROGRAM: &str = "by-program";

/// The options of `add` and `edit`, onto `action`; where it is to be kept,
/// if that was said.
fn options(action: &mut Action, args: &[&str]) -> Result<Option<bool>, String> {
    let mut shared = None;
    let mut at = 0;
    while let Some(&word) = args.get(at) {
        let value = args.get(at + 1).copied();
        let took = match (word, value) {
            ("--name", Some(v)) => {
                action.name = v.trim().to_owned();
                2
            }
            ("--command", Some(v)) => {
                action.command = v.trim().to_owned();
                2
            }
            ("--icon", Some(v)) if ICONS.contains(&v) => {
                action.icon = v.to_owned();
                2
            }
            ("--icon", Some(v)) => return Err(format!("{v} is no icon. Use one of {}.", ICONS.join(", "))),
            ("--key", Some(v)) => {
                action.key = v.parse::<u8>().ok().filter(|k| *k <= KEYS).ok_or("Use --key 1 to 9, or 0 for none.")?;
                2
            }
            ("--when", Some(v)) => {
                action.when = When::of(v).ok_or("Use --when made, deleting or never.")?;
                2
            }
            ("--opens", _) => {
                action.opens = true;
                1
            }
            ("--no-opens", _) => {
                action.opens = false;
                1
            }
            ("--shared", _) => {
                shared = Some(true);
                1
            }
            ("--own", _) => {
                shared = Some(false);
                1
            }
            _ => return Err(format!("{word} is not an option here. See moonship projects help.")),
        };
        at += took;
    }
    Ok(shared)
}

/// Changes the actions of the project at `root`, asked by a person or by a
/// program in one of the Terminals. What its list says then.
///
/// An action is named by its id, as the list says it; a name serves too
/// where no id is that word and one action alone bears it. `--shown HASH`
/// right after it is what the sheet showed of a repository's action, its
/// `hash`: a press on what the file no longer says is refused.
pub fn change(root: &str, args: &[&str], who: Result<(), String>) -> Result<String, String> {
    let person = who.is_ok();
    // A program is told in the words its check gave.
    let refused = || who.clone().err().unwrap_or_else(|| PERSON.into());
    if needs_person(args) && !person {
        return Err(refused());
    }
    change_kept(None, |all| changing(all, root, args, person, &refused))?;
    Ok(answer(root))
}

/// The same in what is kept, which is this one's until it is written: no Deny
/// is lost to a press in between.
fn changing(all: &mut BTreeMap<String, Kept>, root: &str, args: &[&str], person: bool, refused: &dyn Fn() -> String) -> Result<(), String> {
    let mut kept = all.get(root).cloned().unwrap_or_default();
    let body = read(Path::new(root), FILE);
    let old = body.as_deref().map(shared_of).unwrap_or_default();
    let mut repository: Vec<Action> = old.iter().map(|s| s.action.clone()).collect();
    let setups = super::setup::load();
    let listed = list_of(root, Some(&kept), &setups, old);
    let same = |a: &Action, name: &str| a.name.eq_ignore_ascii_case(name);
    let mut repository_changed = false;
    match args {
        ["add", name, command, rest @ ..] => {
            let mut action = Action { name: name.trim().to_owned(), command: command.trim().to_owned(), icon: ICONS[0].into(), ..Action::default() };
            let shared = options(&mut action, rest)?.unwrap_or(false);
            check(&action)?;
            if listed.iter().any(|l| l.source == Source::Setup && same(&l.action, &action.name)) {
                return Err("Setup is the project's setup: change it with projects setup, or call this one otherwise.".into());
            }
            if action.when != When::Pressed && !shared && !person {
                return Err(refused());
            }
            if shared {
                // A person's own words, and the key they gave it.
                if person {
                    if action.when != When::Pressed {
                        allow(&mut kept, &action);
                    }
                    see(&mut kept, &action);
                }
                put(&mut repository, action, MOST)?;
                repository_changed = true;
            } else {
                put(&mut kept.actions, action, MOST)?;
            }
        }
        ["edit", word, rest @ ..] => {
            let (shown, rest) = shown_of(rest);
            let was = pick(&listed, word)?.clone();
            if was.source == Source::Setup {
                return Err("Change the setup with projects setup.".into());
            }
            if let Some(shown) = shown
                && was.source == Source::Repository
                && consent(&was.action) != shown
            {
                return Err(changed(&was.action.name));
            }
            // What runs by itself is changed by a person alone: its
            // command too.
            if was.source == Source::Own && was.action.when != When::Pressed && !person {
                return Err(refused());
            }
            let mut action = was.action.clone();
            let shared = options(&mut action, rest)?.unwrap_or(was.source == Source::Repository);
            check(&action)?;
            if listed.iter().any(|l| l.id != was.id && same(&l.action, &action.name)) {
                return Err(format!("This project has an action called {} already.", action.name));
            }
            // What runs by itself as one's own is a person's word alone.
            if action.when != When::Pressed && !shared && !person {
                return Err(refused());
            }
            // Where it was is where it is taken from, and where it goes
            // back to in its list: it keeps its place.
            let own_at = kept.actions.iter().position(|a| same(a, &was.action.name));
            let shared_at = repository.iter().position(|a| same(a, &was.action.name));
            if was.source == Source::Own
                && let Some(at) = own_at
            {
                kept.actions.remove(at);
            }
            if shared || was.source == Source::Repository {
                repository.retain(|a| !same(a, &was.action.name) && !same(a, &action.name));
                repository_changed = true;
            }
            if shared {
                // A person's yes goes with what they change: to what they
                // allowed before, to the moment they chose, to the command
                // they wrote; and a key they saw or gave stays seen. An icon
                // changed allows nothing.
                if person {
                    if action.when != When::Pressed && (was.on || action.when != was.action.when || action.command != was.action.command) {
                        allow(&mut kept, &action);
                    }
                    if !was.unseen || action.key != was.action.key {
                        see(&mut kept, &action);
                    }
                }
                let at = shared_at.unwrap_or(repository.len()).min(repository.len());
                if repository.len() >= MOST {
                    return Err(format!("A repository keeps up to {MOST} actions."));
                }
                repository.insert(at, action);
            } else {
                if kept.actions.len() >= MOST {
                    return Err(format!("A project keeps up to {MOST} actions."));
                }
                let at = own_at.unwrap_or(kept.actions.len()).min(kept.actions.len());
                kept.actions.insert(at, action);
            }
        }
        ["remove", word] => {
            let was = pick(&listed, word)?.clone();
            match was.source {
                Source::Own => kept.actions.retain(|a| !same(a, &was.action.name)),
                Source::Repository => {
                    repository.retain(|a| !same(a, &was.action.name));
                    repository_changed = true;
                }
                Source::Setup => return Err("Clear the setup with projects setup FOLDER --clear.".into()),
            }
        }
        ["allow" | "deny", word, rest @ ..] => {
            let (shown, rest) = shown_of(rest);
            if !rest.is_empty() {
                return Err(USAGE.into());
            }
            let was = pick(&listed, word)?;
            if was.source != Source::Repository {
                return Err(format!("{} is not the repository's: it runs as you set it.", was.action.name));
            }
            let hash = consent(&was.action);
            if args[0] == "allow" && shown.is_some_and(|shown| shown != hash) {
                return Err(changed(&was.action.name));
            }
            kept.allowed.retain(|h| *h != hash);
            if args[0] == "allow" {
                kept.allowed.push(hash);
            }
        }
        // The sheet showed a repository's key: it runs its action now.
        ["seen", mark] => {
            if listed.iter().any(|l| l.source == Source::Repository && key_mark(&l.action) == *mark) && !kept.seen.iter().any(|m| m == mark) {
                kept.seen.push((*mark).to_owned());
            }
        }
        ["last", word] => kept.last = pick(&listed, word)?.id.clone(),
        _ => return Err(USAGE.into()),
    }
    let unread = broken_of(Path::new(root), body.as_deref());
    if repository_changed {
        if unread {
            return Err(format!("{FILE} cannot be read: correct it or take it away, and Moonship writes it again. It writes nothing over it."));
        }
        write_shared(Path::new(root), body.as_deref(), &repository)?;
    }
    // Consents to what the repository no longer says go, and keys seen of
    // it; while its file cannot be read, say in the middle of a merge,
    // they stay.
    if !unread {
        let now = list_with(root, Some(&kept), &setups);
        kept.allowed.retain(|h| now.iter().any(|l| l.source == Source::Repository && consent(&l.action) == *h));
        kept.seen.retain(|m| now.iter().any(|l| l.source == Source::Repository && key_mark(&l.action) == *m));
    }
    if all.contains_key(root) || kept != Kept::default() {
        all.insert(root.to_owned(), kept);
    }
    Ok(())
}

const USAGE: &str = "Use add NAME COMMAND, edit ID, remove ID, allow ID, deny ID or run ID.";

/// The action a word names: the one of that id; else the one alone that
/// bears that name, as a person may type it.
fn pick<'a>(listed: &'a [Listed], word: &str) -> Result<&'a Listed, String> {
    if let Some(one) = listed.iter().find(|l| l.id == word) {
        return Ok(one);
    }
    let named: Vec<&Listed> = listed.iter().filter(|l| l.action.name.eq_ignore_ascii_case(word)).collect();
    match named[..] {
        [one] => Ok(one),
        [] => Err(format!("This project has no action called {word}.")),
        _ => {
            let ids: Vec<&str> = named.iter().map(|l| l.id.as_str()).collect();
            Err(format!("{} actions are called {word}: name one by its id, {}.", named.len(), ids.join(" or ")))
        }
    }
}

/// `--shown HASH` right after an action's id: what the sheet showed of it.
fn shown_of<'a, 'b>(rest: &'b [&'a str]) -> (Option<&'a str>, &'b [&'a str]) {
    match rest {
        ["--shown", hash, rest @ ..] => (Some(*hash), rest),
        rest => (None, rest),
    }
}

/// Why a press on what the sheet showed of a repository's action did
/// nothing.
fn changed(name: &str) -> String {
    format!("{name} changed in {FILE} since it was shown. Here it is as it is now.")
}

/// A repository's key a person saw or gave runs its action.
fn see(kept: &mut Kept, action: &Action) {
    let mark = key_mark(action);
    if action.key > 0 && !kept.seen.contains(&mark) {
        kept.seen.push(mark);
    }
}

fn allow(kept: &mut Kept, action: &Action) {
    let hash = consent(action);
    if !kept.allowed.contains(&hash) {
        kept.allowed.push(hash);
    }
}

fn check(action: &Action) -> Result<(), String> {
    if !valid_name(&action.name) {
        return Err(format!("Give the action a name of one line, up to {NAME_MOST} characters."));
    }
    if !valid_command(&action.command) {
        return Err("Give the action a command, up to 16 KB.".into());
    }
    Ok(())
}

/// Puts `action` in `list`: in the place of one of the same name, else at
/// its end.
fn put(list: &mut Vec<Action>, action: Action, most: usize) -> Result<(), String> {
    match list.iter().position(|a| a.name.eq_ignore_ascii_case(&action.name)) {
        Some(at) => list[at] = action,
        None if list.len() >= most => return Err(format!("A project keeps up to {most} actions.")),
        None => list.push(action),
    }
    Ok(())
}

/// The action a word names of the project a folder is in, with its
/// project's root: its id, or a name it alone bears.
pub fn find(folder: &str, word: &str) -> Result<(Listed, String), String> {
    let root = project_of(folder);
    let all = load();
    let listed = list(&root, all.get(&root));
    pick(&listed, word).map(|listed| (listed.clone(), root.clone()))
}

/// Notes the action run last of a project, for its button. The Core waits
/// for no one: while another program changes what is kept, which looks at the
/// project's folder for it, it is not noted.
pub fn note_last(root: &str, id: &str) {
    if small::store(KEPT).is_none_or(|store| store.is_busy()) {
        return;
    }
    let _ = change_kept(None, |all| {
        id.clone_into(&mut all.entry(root.to_owned()).or_default().last);
        Ok(())
    });
}

/// The word that asks a computer to run an action of the workspace a
/// Terminal opens in: `action:test`.
pub const WORD: &str = "action:";

/// What follows the word where the Core starts an action by itself as a
/// workspace is made, with the [`consent`] it had then.
pub const MADE: &str = "--made";

/// What a Terminal of an action runs: the words of its program, the
/// Terminal's name, and the word it is known by.
pub type Program = (Vec<String>, String, String);

/// The program of a Terminal opened with `action:ID` in `folder`: this
/// program runs the action's command with the person's shell; the
/// Terminal's name, and the word it is known by. The action is the one of
/// that id alone; one started as a workspace is made runs only where a
/// person said so of it as it is now.
pub fn program_of(exe: &str, argv: &[String], folder: &str) -> Option<Result<Program, String>> {
    let (word, made) = match argv {
        [word] => (word, None),
        [word, flag, hash] if flag == MADE => (word, Some(hash.as_str())),
        _ => return None,
    };
    let id = word.strip_prefix(WORD)?;
    let root = project_of(folder);
    let all = load();
    let Some(listed) = list(&root, all.get(&root)).into_iter().find(|l| l.id == id) else {
        return Some(Err(format!("This project has no action {id}.")));
    };
    if let Some(hash) = made
        && (listed.source == Source::Setup || listed.action.when != When::Made || !listed.on || consent(&listed.action) != hash)
    {
        return Some(Err(format!("{} no longer runs by itself as a workspace is made.", listed.action.name)));
    }
    note_last(&root, &listed.id);
    let name = Path::new(folder).file_name().and_then(|n| n.to_str()).unwrap_or_default().to_owned();
    let argv = [exe, "act", "--name", &listed.action.name, "--root", &root, "--path", folder, "--workspace", &name, "--", &listed.action.command]
        .into_iter()
        .map(str::to_owned)
        .collect();
    Some(Ok((argv, listed.action.name, format!("{WORD}{}", listed.id))))
}

/// What the Core opens as a workspace in `folder` is made: of its project,
/// the actions a person said may run then, each by its id with what they
/// said yes to. The setup runs first in the agent's own Terminal, as
/// before.
pub fn made(folder: &str) -> Vec<Vec<String>> {
    let root = project_of(folder);
    if root == folder {
        return vec![];
    }
    let all = load();
    list(&root, all.get(&root))
        .into_iter()
        .filter(|l| l.source != Source::Setup && l.action.when == When::Made && l.on)
        .map(|l| vec![format!("{WORD}{}", l.id), MADE.to_owned(), consent(&l.action)])
        .collect()
}

/// The actions to run before a workspace in `folder` is deleted.
pub fn deleting(folder: &str) -> Vec<Action> {
    let root = project_of(folder);
    let all = load();
    list(&root, all.get(&root)).into_iter().filter(|l| l.source != Source::Setup && l.action.when == When::Deleting && l.on).map(|l| l.action).collect()
}

/// Runs the actions that go before a workspace is deleted, in its folder,
/// each for at most `most` and all for at most twice that: none that fails
/// lets it go. Why not, in a person's words, with the end of what it said.
/// `ports` is the first of the workspace's own, where it has some.
pub fn before_deleting(root: &str, folder: &str, name: &str, ports: Option<u16>, most: std::time::Duration) -> Result<(), String> {
    use std::process::Stdio;
    use std::time::Instant;
    let started = Instant::now();
    for action in deleting(folder) {
        let mut run = super::setup::runner(&action.command, root, folder, name);
        as_a_terminal(&mut run, folder, ports);
        // What it says goes to a file of its own, never through a pipe: a
        // program it leaves running holds a pipe open for as long as it
        // runs, and one stream read to its end before the other stalls a
        // command that fills the other first.
        let said = said_file();
        let (out, err) = match said.as_ref().map(|file| (file.try_clone(), file.try_clone())) {
            Some((Ok(out), Ok(err))) => (Stdio::from(out), Stdio::from(err)),
            _ => (Stdio::null(), Stdio::null()),
        };
        run.stdout(out).stderr(err);
        crate::sys::own_session(&mut run);
        let mut child = run.spawn().map_err(|e| format!("{} could not start, so nothing was deleted: {e}", action.name))?;
        // The copies of the file the command held for it are closed: the
        // child has its own.
        drop(run);
        let until = Instant::now() + most;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) if Instant::now() < until && started.elapsed() < most * 2 => std::thread::sleep(std::time::Duration::from_millis(50)),
                _ => {
                    let _ = crate::sys::signal_group(child.id() as i32, crate::sys::SIGKILL);
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
            }
        };
        // Once it ended, what it left running is left alone.
        let end = said.as_ref().map(end_of).unwrap_or_default();
        let end = if end.is_empty() { String::new() } else { format!(" It said: {end}") };
        match status {
            Some(status) if status.success() => {}
            Some(status) => {
                let how = status.code().map_or_else(|| "was stopped".to_owned(), |code| format!("ended with {code}"));
                return Err(format!("{} {how}, so nothing was deleted.{end}", action.name));
            }
            None => return Err(format!("{} took too long and was stopped, so nothing was deleted.{end}", action.name)),
        }
    }
    Ok(())
}

/// Gives a command that no Terminal runs what one opened in `folder` would
/// give it: its project's variables and its workspace's ports, and those of
/// no other Terminal, which the one who asked for it may be in.
fn as_a_terminal(run: &mut std::process::Command, folder: &str, ports: Option<u16>) {
    let own: Vec<(String, String)> = std::env::vars_os().filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?))).collect();
    let mut env = own.clone();
    super::ports::take_out(&mut env);
    super::variables::take_out(&mut env);
    super::variables::give(&mut env, folder, None, &[]);
    if let Some(first) = ports {
        super::ports::tell(&mut env, first);
    }
    for (name, _) in own.iter().filter(|(name, _)| !env.iter().any(|(known, _)| known == name)) {
        run.env_remove(name);
    }
    // Where it runs is said already, and stays.
    let said: Vec<std::ffi::OsString> = run.get_envs().map(|(name, _)| name.to_owned()).collect();
    run.envs(env.into_iter().filter(|pair| !own.contains(pair) && !said.iter().any(|name| *name == *pair.0)));
}

/// A file nobody else can open, for what an action says before a
/// workspace is deleted: made in the store's own folder and taken away at
/// once, it lives on only through its descriptors. None where it cannot be
/// made; then what it says goes nowhere.
fn said_file() -> Option<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let place = store_path()?;
    let folder = place.parent()?;
    let name = folder.join(format!(".actions-said-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_file(&name);
    let file = std::fs::OpenOptions::new().read(true).append(true).create_new(true).mode(0o600).open(&name).ok()?;
    std::fs::remove_file(&name).ok()?;
    Some(file)
}

/// The last line of what was said into `file`, read from its end without
/// moving where the rest of it is written; then the file is emptied, so
/// that what a program left running says next holds no more than that.
fn end_of(file: &std::fs::File) -> String {
    use std::os::unix::fs::FileExt;
    const TAIL: u64 = 8 << 10;
    let length = file.metadata().map_or(0, |m| m.len());
    let from = length.saturating_sub(TAIL);
    let mut bytes = vec![0; usize::try_from(length - from).unwrap_or(0)];
    let read = file.read_at(&mut bytes, from).unwrap_or(0);
    bytes.truncate(read);
    let _ = file.set_len(0);
    last_line(&String::from_utf8_lossy(&bytes))
}

/// How a program ended, by its wait status: the code it exited with, or
/// none where a signal ended it.
pub fn exit_code(status: i32) -> Option<i32> {
    (status & 0x7f == 0).then_some((status >> 8) & 0xff)
}

/// The last `most` lines of a Terminal's rows, without the empty ones at
/// its end.
pub fn tail(rows: &[String], most: usize) -> String {
    let end = rows.iter().rposition(|row| !row.trim().is_empty()).map_or(0, |at| at + 1);
    let rows = rows.get(..end).unwrap_or_default();
    let start = rows.len().saturating_sub(most);
    rows.get(start..).unwrap_or_default().iter().map(|row| row.trim_end()).collect::<Vec<_>>().join("\n")
}

/// The last line with words of what a program said, without what does
/// not show, at most 200 characters.
fn last_line(text: &str) -> String {
    let line = text.lines().rev().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
    line.chars().filter(|c| !c.is_control()).take(200).collect()
}

/// What a POSIX shell runs to be the person's own, as a setup's runner,
/// but with the Terminal for input: a dev server and a test that watches
/// take keys. What the startup files print waits on input's place, which
/// is the Terminal too: it was opened for reading and writing.
const AS_THEIRS: &str = r#"exec 0>&1 1>/dev/null 2>&1
exec "$0" -l -i -c 'exec 1>&0 2>&0; set +m; trap "exit 130" INT; (eval "$1")' "$0" "$1""#;

/// How an action runs in its Terminal: with the person's shell, in the
/// workspace, as `projects::setup::runner` says, input from the Terminal.
fn runner(command: &str, root: &str, path: &str, name: &str) -> std::process::Command {
    use std::process::{Command, Stdio};
    let mut run = super::setup::runner(command, root, path, name);
    let shell = std::env::var("SHELL").ok().filter(|s| s.starts_with('/'));
    if let Some(shell) = shell.filter(|shell| crate::resume::posix(shell)) {
        let mut theirs = Command::new("/bin/sh");
        theirs.args(["-c", AS_THEIRS, &shell, command]);
        crate::sys::interrupt_in_child(&mut theirs);
        if !path.is_empty() {
            theirs.current_dir(path);
        }
        for (key, value) in run.get_envs() {
            match value {
                Some(value) => theirs.env(key, value),
                None => theirs.env_remove(key),
            };
        }
        run = theirs;
    }
    run.stdin(Stdio::inherit());
    run
}

const ACT_USAGE: &str = "moonship act --name NAME --root FOLDER --path FOLDER --workspace NAME -- COMMAND";

/// `moonship act`: what an action's Terminal runs. Its command, as the
/// person's own Terminal runs it, in front, so that Control-C ends it and
/// all it started; then a line that says how it ended, and the Terminal
/// ends with it: 0 where it did its work, 130 where it was stopped.
pub fn act(args: &[&str]) -> Result<u8, String> {
    use std::io::Write;
    let at = args.iter().position(|a| *a == "--").ok_or(ACT_USAGE)?;
    let (flags, rest) = (&args[..at], &args[at + 1..]);
    let [command] = rest else { return Err(ACT_USAGE.into()) };
    let (mut name, mut root, mut path, mut workspace) = ("", "", "", "");
    for pair in flags.chunks(2) {
        match pair {
            ["--name", v] => name = v,
            ["--root", v] => root = v,
            ["--path", v] => path = v,
            ["--workspace", v] => workspace = v,
            _ => return Err(ACT_USAGE.into()),
        }
    }
    let mut out = std::io::stdout().lock();
    for (k, line) in command.lines().enumerate() {
        let _ = write!(out, "\x1b[2m{} {line}\x1b[0m\r\n", if k == 0 { "$" } else { " " });
    }
    let _ = out.flush();
    drop(out);
    let mut run = runner(command, root, path, workspace);
    // Control-C is for the command, never this program, which then says
    // how it ended.
    crate::sys::ignore_interrupt(true);
    let ended = crate::sys::in_front(&mut run).and_then(|mut child| child.wait());
    let _ = crate::sys::foreground(0, crate::sys::own_group());
    let (said, code) = match ended {
        Ok(status) if super::setup::stopped(status) => (format!("{name} was stopped."), 130),
        Ok(status) => match status.code() {
            Some(0) => (format!("{name} is done."), 0),
            Some(code) => (format!("{name} failed (exit {code})."), code.clamp(1, 255) as u8),
            None => (format!("{name} was stopped."), 130),
        },
        Err(e) => (format!("{name} could not start: {e}"), 127),
    };
    let mut out = std::io::stdout().lock();
    let _ = write!(out, "\r\n\x1b[1m{said}\x1b[0m\r\n");
    let _ = out.flush();
    Ok(code)
}

/// What the project's main checkout at `root` proposes: what the other
/// tools' files name, then the scripts, targets and recipes of its own
/// files, each name once, without what is there already.
pub fn propose(root: &Path) -> Vec<Proposal> {
    let mut out: Vec<Proposal> = vec![];
    let mut add = |action: Action, from: &str| {
        if out.len() < PROPOSED_MOST
            && valid_name(&action.name)
            && valid_command(&action.command)
            && !out.iter().any(|p| p.action.name.eq_ignore_ascii_case(&action.name) || p.action.command == action.command)
        {
            out.push(Proposal { action, from: from.to_owned() });
        }
    };
    if let Some(text) = read(root, "t3.json") {
        for action in t3(&text) {
            add(action, "t3.json");
        }
    }
    if let Some(text) = read(root, "orca.yaml") {
        for action in orca(&text) {
            add(action, "orca.yaml");
        }
    }
    for (file, reader) in [(".conductor/settings.toml", true), ("conductor.json", false)] {
        if let Some(text) = read(root, file) {
            for action in conductor(&text, reader) {
                add(action, file);
            }
        }
    }
    // Where the person's shell cannot say "the port, or else 5173".
    let fish = std::env::var("SHELL").is_ok_and(|shell| shell.ends_with("/fish"));
    if let Some(text) = read(root, "package.json") {
        let manager = manager(root, &text);
        for action in package(&text, manager, fish) {
            add(action, "package.json");
        }
    }
    if let Some(text) = read(root, "manage.py") {
        for action in django(&text, root.join("uv.lock").is_file(), fish) {
            add(action, "manage.py");
        }
    }
    for file in ["Makefile", "makefile", "GNUmakefile"] {
        if let Some(text) = read(root, file) {
            for action in make(&text) {
                add(action, file);
            }
            break;
        }
    }
    for file in ["justfile", "Justfile", ".justfile"] {
        if let Some(text) = read(root, file) {
            for action in just(&text) {
                add(action, file);
            }
            break;
        }
    }
    if let Some(text) = read(root, "Cargo.toml") {
        for action in cargo(root, &text) {
            add(action, "Cargo.toml");
        }
    }
    if let Some(text) = read(root, "Procfile") {
        for action in procfile(&text) {
            add(action, "Procfile");
        }
    }
    out
}

/// "Dev" of `dev`, "Test:unit" of `test:unit`.
fn titled(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// The icon a name suggests, and whether its address opens.
pub fn icon_of(name: &str) -> (&'static str, bool) {
    let name = name.to_ascii_lowercase();
    let starts = |words: &[&str]| words.iter().any(|w| name == *w || name.starts_with(&format!("{w}:")) || name.starts_with(&format!("{w}-")) || name.starts_with(&format!("{w}_")));
    if starts(&["dev", "start", "serve", "server", "preview", "watch", "run"]) {
        ("play", starts(&["dev", "start", "serve", "server", "preview"]))
    } else if starts(&["test", "tests", "spec", "e2e", "check-test"]) {
        ("test", false)
    } else if starts(&["lint", "format", "fmt", "typecheck", "check", "clippy", "tsc", "prettier", "eslint"]) {
        ("lint", false)
    } else if starts(&["build", "compile", "bundle", "dist", "release"]) {
        ("build", false)
    } else if starts(&["debug", "inspect"]) {
        ("debug", false)
    } else if starts(&["setup", "install", "bootstrap", "migrate", "db", "seed", "clean", "generate", "codegen", "prepare"]) {
        ("configure", false)
    } else {
        ("play", false)
    }
}

fn named(word: &str, command: String) -> Action {
    let (icon, opens) = icon_of(word);
    Action { name: titled(word), command, icon: icon.into(), key: 0, opens, when: When::Pressed }
}

/// The package manager the lock file names, or the `packageManager` field.
fn manager(root: &Path, package: &str) -> &'static str {
    let field = json::parse(package).and_then(|v| v.get("packageManager").and_then(Value::as_str).map(str::to_owned)).unwrap_or_default();
    for (prefix, name) in [("pnpm@", "pnpm"), ("yarn@", "yarn"), ("bun@", "bun"), ("npm@", "npm")] {
        if field.starts_with(prefix) {
            return name;
        }
    }
    let has = |name: &str| root.join(name).is_file();
    if has("pnpm-lock.yaml") {
        "pnpm"
    } else if has("bun.lock") || has("bun.lockb") {
        "bun"
    } else if has("yarn.lock") {
        "yarn"
    } else {
        "npm"
    }
}

/// `command` with the port its workspace has as its last word, or `usual`
/// where it has none, for a server that does not read `PORT` itself. fish
/// has no such words: there a shell that does runs it.
fn at_its_port(command: &str, usual: u16, fish: bool) -> String {
    let command = format!("{command} ${{PORT:-{usual}}}");
    if fish { format!("sh -c '{command}'") } else { command }
}

/// Whether a script ends by starting Vite's own server, and says no port
/// itself: what is written after the script's name is then Vite's.
fn starts_vite(script: &str) -> bool {
    let last = script.rsplit(['&', '|', ';']).next().unwrap_or_default();
    let before = |word: &&str| word.contains('=') || ["cross-env", "npx", "bunx", "--bun"].contains(word);
    let mut words = last.split_whitespace().skip_while(before);
    words.next() == Some("vite") && !words.any(|word| ["build", "preview", "optimize"].contains(&word) || word.starts_with("--port"))
}

/// What serves a Django project; `uv` where its packages are uv's.
fn django(manage: &str, uv: bool, fish: bool) -> Vec<Action> {
    if !manage.contains("DJANGO_SETTINGS_MODULE") {
        return vec![];
    }
    let run = if uv { "uv run " } else { "" };
    vec![named("server", at_its_port(&format!("{run}python manage.py runserver"), 8000, fish))]
}

/// The scripts of a `package.json`, run with its package manager; not
/// those a package manager runs by itself around others.
fn package(text: &str, manager: &str, fish: bool) -> Vec<Action> {
    let Some(value) = json::parse(text) else { return vec![] };
    let Some(Value { kind: Kind::Object(scripts), .. }) = value.get("scripts") else { return vec![] };
    let names: Vec<&str> = scripts.iter().map(|m| m.name.as_str()).collect();
    let lifecycle = ["install", "preinstall", "postinstall", "prepare", "prepublish", "prepublishOnly", "prepack", "postpack", "publish", "version", "preversion", "postversion", "dependencies"];
    let mut out = vec![];
    for member in scripts {
        let name = member.name.as_str();
        if member.value.as_str().is_none_or(|s| s.trim().is_empty())
            || lifecycle.contains(&name)
            || ["pre", "post"].iter().any(|p| name.strip_prefix(p).is_some_and(|rest| names.contains(&rest)))
            || name.chars().any(|c| c.is_whitespace() || c.is_control() || c == '\'' || c == '"')
        {
            continue;
        }
        let command = match manager {
            "npm" if name == "test" || name == "start" => format!("npm {name}"),
            "npm" => format!("npm run {name}"),
            "yarn" => format!("yarn {name}"),
            "bun" => format!("bun run {name}"),
            _ => format!("pnpm {name}"),
        };
        let vite = member.value.as_str().is_some_and(starts_vite);
        // npm takes for its own what no `--` stands before.
        let command = match manager {
            _ if !vite => command,
            "npm" => at_its_port(&format!("{command} -- --port"), 5173, fish),
            _ => at_its_port(&format!("{command} --port"), 5173, fish),
        };
        out.push(named(name, command));
    }
    out
}

/// The targets of a Makefile a person runs: not a pattern, a special one
/// or a variable.
fn make(text: &str) -> Vec<Action> {
    let mut out = vec![];
    for line in text.lines() {
        if line.starts_with(['\t', ' ', '#', '.']) {
            continue;
        }
        let Some((targets, rest)) = line.split_once(':') else { continue };
        if rest.starts_with('=') || targets.contains(['=', '%', '$', '?', '+']) {
            continue;
        }
        for target in targets.split_whitespace() {
            if target.chars().all(|c| c.is_ascii_alphanumeric() || "_-./".contains(c))
                && target.starts_with(|c: char| c.is_ascii_alphanumeric())
                && !target.contains('/')
                && !target.contains('.')
            {
                out.push(named(target, format!("make {target}")));
            }
        }
    }
    out
}

/// The recipes of a justfile, but its private ones.
fn just(text: &str) -> Vec<Action> {
    let mut out = vec![];
    let mut private = false;
    for line in text.lines() {
        if line.starts_with('[') {
            private |= line.contains("private");
            continue;
        }
        if line.starts_with([' ', '\t', '#']) || line.trim().is_empty() {
            if !line.trim().is_empty() && !line.starts_with('#') {
                private = false;
            }
            continue;
        }
        let first = line.split_whitespace().next().unwrap_or_default();
        if ["set", "alias", "export", "import", "mod"].contains(&first) || line.contains(":=") {
            private = false;
            continue;
        }
        let head = line.split(':').next().unwrap_or_default();
        let recipe = head.split_whitespace().next().unwrap_or_default().trim_start_matches('@');
        let was_private = std::mem::take(&mut private);
        if line.contains(':')
            && !recipe.is_empty()
            && !recipe.starts_with('_')
            && !was_private
            && recipe.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            out.push(named(recipe, format!("just {recipe}")));
        }
    }
    out
}

/// What cargo does for a Rust project: its build, its tests, clippy, and
/// running it where it has a program.
fn cargo(root: &Path, text: &str) -> Vec<Action> {
    let package = text.lines().any(|l| l.trim() == "[package]");
    let workspace = text.lines().any(|l| l.trim() == "[workspace]");
    if !package && !workspace {
        return vec![];
    }
    let mut out = vec![
        Action { name: "Build".into(), command: "cargo build".into(), icon: "build".into(), ..Action::default() },
        Action { name: "Test".into(), command: "cargo test".into(), icon: "test".into(), ..Action::default() },
        Action { name: "Lint".into(), command: "cargo clippy --all-targets".into(), icon: "lint".into(), ..Action::default() },
    ];
    if package && root.join("src/main.rs").is_file() {
        out.insert(0, Action { name: "Run".into(), command: "cargo run".into(), icon: "play".into(), ..Action::default() });
    }
    out
}

/// The processes of a Procfile, each a line `name: command`.
fn procfile(text: &str) -> Vec<Action> {
    let mut out = vec![];
    for line in text.lines() {
        let Some((name, command)) = line.split_once(':') else { continue };
        let name = name.trim();
        if name.is_empty() || name.starts_with('#') || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            continue;
        }
        let mut action = named(name, command.trim().to_owned());
        action.icon = "play".into();
        out.push(action);
    }
    out
}

/// T3 Code's scripts, but the one that is its setup, with their icons,
/// which are Moonship's too.
fn t3(text: &str) -> Vec<Action> {
    let Some(value) = json::parse(text) else { return vec![] };
    let Some(Value { kind: Kind::Array(scripts), .. }) = value.get("scripts") else { return vec![] };
    let mut out = vec![];
    for script in scripts {
        if script.get("runOnWorktreeCreate").is_some_and(|v| text.get(v.start..v.end) == Some("true")) {
            continue;
        }
        let (Some(name), Some(command)) = (script.get("name").and_then(Value::as_str), script.get("command").and_then(Value::as_str)) else { continue };
        let icon = script.get("icon").and_then(Value::as_str).filter(|i| ICONS.contains(i)).unwrap_or(ICONS[0]);
        let opens = script.get("previewUrl").and_then(Value::as_str).is_some();
        out.push(Action { name: name.trim().to_owned(), command: command.trim().to_owned(), icon: icon.into(), key: 0, opens, when: When::Pressed });
    }
    out
}

/// Orca's tabs with a command, which open when a workspace is made, and its
/// archive script, which runs before one is deleted.
fn orca(text: &str) -> Vec<Action> {
    let mut out = vec![];
    let lines: Vec<&str> = text.lines().collect();
    if let Some(start) = lines.iter().position(|l| l.trim_end() == "defaultTabs:") {
        let mut tab: (Option<String>, Option<String>) = (None, None);
        let mut tabs = vec![];
        for line in lines.iter().skip(start + 1) {
            if !line.starts_with([' ', '-']) && !line.trim().is_empty() {
                break;
            }
            let trimmed = line.trim();
            let item = trimmed.strip_prefix("- ");
            if item.is_some() || trimmed == "-" {
                tabs.push(std::mem::take(&mut tab));
            }
            let field = item.unwrap_or(trimmed);
            if let Some((key, value)) = field.split_once(':') {
                let value = scalar(value);
                match key.trim() {
                    "title" => tab.0 = value,
                    "command" => tab.1 = value,
                    _ => {}
                }
            }
        }
        tabs.push(tab);
        for (n, (title, command)) in tabs.into_iter().enumerate() {
            if let Some(command) = command {
                let name = title.unwrap_or_else(|| format!("Tab {n}"));
                out.push(Action { name, command, icon: "play".into(), key: 0, opens: false, when: When::Made });
            }
        }
    }
    if let Some(command) = super::setup::yaml(text, "scripts", "archive") {
        out.push(Action { name: "Archive".into(), command, icon: "configure".into(), key: 0, opens: false, when: When::Deleting });
    }
    out
}

/// A plain or quoted YAML scalar on one line.
fn scalar(value: &str) -> Option<String> {
    let value = value.trim();
    let text = if let Some(body) = value.strip_prefix('"') {
        json::parse(&format!("\"{}", body.split(" #").next()?.trim_end())).and_then(|v| v.as_str().map(str::to_owned))?
    } else if let Some(body) = value.strip_prefix('\'') {
        body.strip_suffix('\'')?.replace("''", "'")
    } else {
        value.split(" #").next()?.trim().to_owned()
    };
    (!text.is_empty()).then_some(text)
}

/// Conductor's run and archive scripts.
fn conductor(text: &str, toml: bool) -> Vec<Action> {
    let read = |key: &str| {
        if toml {
            super::setup::toml(text, &["scripts", key])
        } else {
            json::parse(text).and_then(|v| v.get("scripts")?.get(key)?.as_str().map(str::to_owned))
        }
    };
    let mut out = vec![];
    if let Some(command) = read("run") {
        out.push(Action { name: "Run".into(), command, icon: "play".into(), key: 0, opens: true, when: When::Pressed });
    }
    if let Some(command) = read("archive") {
        out.push(Action { name: "Archive".into(), command, icon: "configure".into(), key: 0, opens: false, when: When::Deleting });
    }
    out
}

/// What a Terminal shows after `command`, which [`act`] writes there before
/// it runs it: an address named in the command is not what its server says.
/// All of it where it does not begin with that, or no longer does.
pub fn after_command<'a>(shown: &'a str, command: &str) -> &'a str {
    let mut rest = shown;
    // Without its blanks: a narrow Terminal breaks it anywhere.
    for c in std::iter::once('$').chain(command.chars().filter(|c| !c.is_whitespace())) {
        let Some(after) = rest.trim_start().strip_prefix(c) else { return shown };
        rest = after;
    }
    rest
}

/// The first address on this computer a program printed: what a dev
/// server says once it listens, such as `http://localhost:5173/`.
pub fn address(text: &str) -> Option<String> {
    for (at, _) in text.match_indices("http") {
        let rest = text.get(at..)?;
        let end = rest.find(|c: char| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\'' | '<' | '>' | ')' | ']' | '`')).unwrap_or(rest.len());
        let url = rest.get(..end)?.trim_end_matches(['.', ',', ';']);
        let Some(after) = url.strip_prefix("http://").or_else(|| url.strip_prefix("https://")) else { continue };
        let host = after.split('/').next().unwrap_or_default();
        let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
        if matches!(name, "localhost" | "127.0.0.1" | "0.0.0.0" | "[::1]" | "[::]") || name.ends_with(".localhost") {
            let port = host.rsplit_once(':').and_then(|(_, port)| port.parse::<u16>().ok());
            if port.is_some() || name.ends_with("localhost") {
                // An address every program listens on is reached on this one.
                return Some(url.replacen("0.0.0.0", "localhost", 1).replacen("[::]", "localhost", 1));
            }
        }
    }
    None
}

/// The port of an address a program printed.
pub fn port(url: &str) -> Option<u16> {
    let (scheme, rest) = url.split_once("://")?;
    let host = rest.split(['/', '?', '#']).next()?;
    match host.rsplit_once(':').map(|(_, port)| port) {
        Some(port) if !port.ends_with(']') => port.parse().ok(),
        _ => Some(if scheme == "https" { 443 } else { 80 }),
    }
}

/// The ports a program that ended named as it said that another listens
/// there already: "listen EADDRINUSE: address already in use :::3000",
/// "Port 3000 is already in use". Empty where it said so and named none, as
/// Django does; none where it said nothing of it.
pub fn in_use(text: &str) -> Option<Vec<u16>> {
    let mut named = None::<Vec<u16>>;
    for line in text.lines() {
        let line = line.to_ascii_lowercase();
        let says = ["eaddrinuse", "addrinuse", "address already in use", "address in use", "connection in use"].iter().any(|words| line.contains(words))
            || ["already in use", "is in use", "already allocated"].iter().any(|words| line.contains(words)) && line.split(|c: char| !c.is_ascii_alphanumeric()).any(|word| word == "port");
        if !says {
            continue;
        }
        let named = named.get_or_insert_default();
        let mut at = 0;
        while let Some(start) = line[at..].find(|c: char| c.is_ascii_digit()).map(|n| at + n) {
            let end = line[start..].find(|c: char| !c.is_ascii_digit()).map_or(line.len(), |n| start + n);
            // Neither the number of an error, a date nor a process.
            let port = [":", "port ", "port=", ", "].iter().any(|before| line[..start].ends_with(before));
            if let Some(n) = line[start..end].parse::<u16>().ok().filter(|n| port && (*n >= 1024 || matches!(n, 80 | 443)))
                && !named.contains(&n)
            {
                named.push(n);
            }
            at = end;
        }
    }
    named
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_projects_own_files_propose_what_a_person_runs_and_nothing_more() {
        let package = r#"{"packageManager":"pnpm@9.1.0","scripts":{"dev":"vite","predev":"x","build":"vite build","test":"vitest","lint":"eslint .","postinstall":"x","bad name":"x"}}"#;
        let names: Vec<(String, String)> = package_of(package).into_iter().map(|a| (a.name, a.command)).collect();
        assert_eq!(names, [("Dev".into(), "pnpm dev --port ${PORT:-5173}".into()), ("Build".into(), "pnpm build".into()), ("Test".into(), "pnpm test".into()), ("Lint".into(), "pnpm lint".into())]);
        let made = make(".PHONY: test\nall: build\nbuild: main.o\n\tcc -o x\nCC := gcc\n%.o: %.c\ntest lint:\n\t./t\nx = y\n$(OUT): a\n");
        assert_eq!(made.iter().map(|a| a.command.as_str()).collect::<Vec<_>>(), ["make all", "make build", "make test", "make lint"]);
        let recipes = just("set shell := [\"bash\"]\nalias b := build\n# Build it\nbuild:\n    cargo build\n[private]\nhelper:\n    x\n_hidden:\n    y\ntest *args: build\n    cargo test {{args}}\n");
        assert_eq!(recipes.iter().map(|a| a.command.as_str()).collect::<Vec<_>>(), ["just build", "just test"]);
        let scripts = t3(r#"{"scripts":[{"name":"Setup","command":"pnpm i","runOnWorktreeCreate":true},{"name":"Dev","command":"pnpm dev","icon":"play","previewUrl":"http://localhost:3000"},{"name":"Check","command":"pnpm check","icon":"lint"}]}"#);
        assert_eq!(scripts.iter().map(|a| (a.name.as_str(), a.icon.as_str(), a.opens)).collect::<Vec<_>>(), [("Dev", "play", true), ("Check", "lint", false)]);
        let tabs = orca("scripts:\n  setup: pnpm i\n  archive: |\n    docker compose down\ndefaultTabs:\n  - title: Agent\n  - title: Server\n    command: pnpm dev\n  - command: \"git status --short\"\nworktree:\n  x: 1\n");
        assert_eq!(tabs.iter().map(|a| (a.name.as_str(), a.command.as_str(), a.when)).collect::<Vec<_>>(), [("Server", "pnpm dev", When::Made), ("Tab 3", "git status --short", When::Made), ("Archive", "docker compose down", When::Deleting)]);
        assert_eq!(procfile("web: bundle exec rails s\n# x: y\nworker: sidekiq\n").len(), 2);
        // What is no JSON, no YAML or no text a program can run proposes
        // nothing and stops nothing.
        for broken in ["", "{", "{\"scripts\":[1,2]}", "\u{0}", "scripts:\n  setup: |\n", "defaultTabs:\n- \n  - title:\n"] {
            let _ = (package_of(broken), make(broken), just(broken), t3(broken), orca(broken), procfile(broken), conductor(broken, true), conductor(broken, false));
        }
    }

    fn package_of(text: &str) -> Vec<Action> {
        package(text, "pnpm", false)
    }

    /// Servers that read no `PORT` are told it, each as its package manager
    /// hands it on; those that read it are started as they always were.
    #[test]
    fn vite_and_django_are_proposed_with_the_workspaces_port() {
        let one = |script: &str, manager: &str, fish: bool| package(&format!(r#"{{"scripts":{{"dev":"{script}"}}}}"#), manager, fish).remove(0).command;
        assert_eq!(one("vite", "npm", false), "npm run dev -- --port ${PORT:-5173}");
        assert_eq!(one("vite", "yarn", false), "yarn dev --port ${PORT:-5173}");
        assert_eq!(one("vite", "bun", false), "bun run dev --port ${PORT:-5173}");
        assert_eq!(one("vite", "pnpm", true), "sh -c 'pnpm dev --port ${PORT:-5173}'");
        for vite in ["vite dev", "vite serve --host", "tsc -b && vite", "NODE_ENV=x cross-env A=b vite", "bunx --bun vite"] {
            assert_eq!(one(vite, "pnpm", false), "pnpm dev --port ${PORT:-5173}", "{vite}");
        }
        // One that says its port keeps it, and what is no server of Vite's
        // is not told any.
        for other in ["vite --port 3000", "vite build", "vite preview", "vite build --watch", "vitest", "next dev", "concurrently vite tsc", "vite & node api.js"] {
            assert_eq!(one(other, "pnpm", false), "pnpm dev", "{other}");
        }
        let manage = "import os\nos.environ.setdefault('DJANGO_SETTINGS_MODULE', 'orbit.settings')\n";
        let served = |uv: bool, fish: bool| django(manage, uv, fish).into_iter().map(|a| (a.name, a.command, a.opens)).collect::<Vec<_>>();
        assert_eq!(served(false, false), [("Server".to_owned(), "python manage.py runserver ${PORT:-8000}".to_owned(), true)]);
        assert_eq!(served(true, true)[0].1, "sh -c 'uv run python manage.py runserver ${PORT:-8000}'");
        assert!(django("from flask_script import Manager\n", false, false).is_empty());
    }

    #[test]
    fn what_a_person_keeps_comes_back_as_it_was_and_a_broken_file_loses_nothing_else() {
        let mut all = BTreeMap::new();
        let dev = Action { name: "Dev".into(), command: "pnpm dev --port 3000 \"x\"\nnext".into(), icon: "play".into(), key: 1, opens: true, when: When::Made };
        let test = Action { name: "Test".into(), command: "pnpm test".into(), icon: "test".into(), ..Action::default() };
        all.insert("/w/orbit".to_owned(), Kept { actions: vec![dev.clone(), test.clone()], allowed: vec!["a".repeat(64)], last: "test".into(), seen: vec!["b".repeat(64)], ..Kept::default() });
        let text = encode(&all);
        assert_eq!(decode(&text), all);
        // One action that cannot be read leaves the others.
        let damaged = text.replace(r#""command":"pnpm test""#, r#""command":"""#);
        assert_eq!(decode(&damaged)["/w/orbit"].actions, [dev]);
        assert!(decode("{").is_empty());
    }

    #[test]
    fn the_repositorys_file_keeps_what_moonship_does_not_read_when_it_is_written_anew() {
        let folder = std::env::temp_dir().join(format!("ms-actions-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join(".moonship")).unwrap();
        let file = folder.join(FILE);
        // Besides what it reads: a member of the team's, an entry it
        // cannot read, and a twin of a name.
        let long = "n".repeat(NAME_MOST + 1);
        let body = format!(
            r#"{{"version":1,"owner":"web team","actions":[{{"name":"Dev","command":"pnpm dev","icon":"play","team":"web"}},{{"name":"{long}","command":"x"}},{{"name":"Lint","command":"pnpm lint"}},{{"name":"dev","command":"twin"}}]}}"#
        );
        std::fs::write(&file, &body).unwrap();
        let old = shared(&folder);
        assert_eq!(old.len(), 2);
        let mut actions: Vec<Action> = old.iter().map(|s| s.action.clone()).collect();
        actions[1].command = "pnpm lint --fix".into();
        actions.push(Action { name: "Test".into(), command: "pnpm test".into(), icon: "test".into(), ..Action::default() });
        write_shared(&folder, Some(&body), &actions).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        for kept in [r#""team":"web""#, r#""owner":"web team""#, &format!(r#"{{"name":"{long}","command":"x"}}"#), r#"{"name":"dev","command":"twin"}"#] {
            assert!(text.contains(kept), "{text}");
        }
        let again: Vec<Action> = shared(&folder).into_iter().map(|s| s.action).collect();
        assert_eq!(again, actions);
        assert!(!broken(&folder));
        // With none of its own left, what it did not read stays.
        let body = std::fs::read_to_string(&file).unwrap();
        write_shared(&folder, Some(&body), &[]).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(shared(&folder).iter().map(|s| s.action.command.as_str()).eq(["twin"]) && text.contains(r#""owner":"web team""#), "{text}");
        std::fs::write(&file, r#"{"version":1,"actions":[{"name":"Dev","command":"pnpm dev"}]}"#).unwrap();
        let body = std::fs::read_to_string(&file).unwrap();
        write_shared(&folder, Some(&body), &[]).unwrap();
        assert!(!file.exists() && !folder.join(".moonship").exists());
        assert!(!broken(&folder));
        // A file in the middle of a merge is not read, and nothing is
        // written over it.
        std::fs::create_dir_all(folder.join(".moonship")).unwrap();
        std::fs::write(&file, "{\"actions\":[\n<<<<<<< HEAD\n").unwrap();
        assert!(broken(&folder) && shared(&folder).is_empty());
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_link_planted_where_the_file_is_first_written_is_not_written_through() {
        let folder = std::env::temp_dir().join(format!("ms-actions-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join(".moonship")).unwrap();
        let victim = folder.join("victim");
        std::fs::write(&victim, "kept\n").unwrap();
        // A repository commits links where Moonship would write first.
        for n in 0..2 {
            let at = folder.join(format!(".moonship/.actions.json.{}{}", std::process::id(), if n == 0 { String::new() } else { format!("-{n}") }));
            std::os::unix::fs::symlink(&victim, at).unwrap();
        }
        let dev = Action { name: "Dev".into(), command: "pnpm dev".into(), icon: "play".into(), ..Action::default() };
        write_shared(&folder, None, std::slice::from_ref(&dev)).unwrap();
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "kept\n");
        assert_eq!(shared(&folder).into_iter().map(|s| s.action).collect::<Vec<_>>(), [dev]);
        assert!(std::fs::symlink_metadata(folder.join(format!(".moonship/.actions.json.{}", std::process::id()))).unwrap().file_type().is_symlink());
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_dev_servers_address_is_found_in_what_it_prints() {
        assert_eq!(address("  VITE v5  ready\n  ➜  Local:   http://localhost:5173/\n").as_deref(), Some("http://localhost:5173/"));
        assert_eq!(address("Listening on http://0.0.0.0:3000.").as_deref(), Some("http://localhost:3000"));
        assert_eq!(address("see https://example.com:443/docs and http://127.0.0.1:8000/").as_deref(), Some("http://127.0.0.1:8000/"));
        assert_eq!(address("http://"), None);
        assert_eq!(address("no address"), None);
        // Of an action's Terminal, not one its command names: shown whole,
        // broken by a narrow Terminal, or scrolled away.
        let command = "API=http://localhost:9000/ pnpm dev\npnpm wait http://localhost:9001/";
        let said = |shown: &str| address(after_command(shown, command));
        assert_eq!(said("$ API=http://localhost:9000/ pnpm dev\n  pnpm wait http://localhost:9001/\n\n"), None);
        assert_eq!(said("$ API=http://localh\nost:9000/ pnpm dev\n  pnpm wait http://loc\nalhost:9001/\n  ➜  Local:   http://localhost:5173/\n").as_deref(), Some("http://localhost:5173/"));
        assert_eq!(said("  ➜  Local:   http://localhost:5173/\n").as_deref(), Some("http://localhost:5173/"));
        assert_eq!(after_command("$ pnpm d", "pnpm dev"), "$ pnpm d");
        for (url, at) in [("http://localhost:5173/", Some(5173)), ("http://localhost:21340", Some(21340)), ("https://127.0.0.1:8443/a:1?b=:2", Some(8443)), ("http://[::1]:3000/", Some(3000)), ("http://orbit.localhost/", Some(80)), ("https://[::1]/", Some(443)), ("http://localhost:x/", None), ("localhost:5173", None)] {
            assert_eq!(port(url), at, "{url}");
        }
    }

    /// What servers say as another program listens where they would, and
    /// the port they name with it, if any.
    #[test]
    fn an_ended_server_says_the_port_that_was_in_use() {
        for (says, ports) in [
            ("Error: listen EADDRINUSE: address already in use :::21340\n    at Server.setupListenHandle [as _listen2] (node:net:1872:16)", vec![21340]),
            ("Error: listen EADDRINUSE: address already in use 127.0.0.1:21340", vec![21340]),
            ("Error: Port 5173 is already in use", vec![5173]),
            ("Address already in use - bind(2) for \"127.0.0.1\" port 3000 (Errno::EADDRINUSE)", vec![3000]),
            ("ERROR:    [Errno 48] error while attempting to bind on address ('127.0.0.1', 8000): address already in use", vec![8000]),
            ("[2026-12-23 10:20:30 +0300] [12345] [ERROR] Connection in use: ('0.0.0.0', 8000)", vec![8000]),
            ("listen tcp :8080: bind: address already in use\nexit status 1", vec![8080]),
            ("Address already in use\nPort 5000 is in use by another program. Either identify and stop that program, or start the server with a different port.", vec![5000]),
            ("Bind for 0.0.0.0:3000 failed: port is already allocated", vec![3000]),
            ("bind() to 0.0.0.0:80 failed (48: Address already in use)", vec![80]),
            ("Error: That port is already in use.", vec![]),
            ("OSError: [Errno 98] Address already in use", vec![]),
            ("Error: Os { code: 48, kind: AddrInUse, message: \"Address already in use\" }", vec![]),
        ] {
            assert_eq!(in_use(says), Some(ports), "{says}");
        }
        for other in ["", "error TS2322: 21340 is not assignable", "The name of this import is already in use", "Local: http://localhost:21340/", "Port 21340 is free"] {
            assert_eq!(in_use(other), None, "{other}");
        }
    }

    #[test]
    fn every_action_has_a_word_of_its_own() {
        assert_eq!(slug("Dev"), "dev");
        assert_eq!(slug("Test: unit"), "test-unit");
        assert_eq!(slug("¿?"), "action");
        assert!(needs_person(&["add", "Dev", "x", "--when", "made"]));
        assert!(!needs_person(&["add", "Dev", "x", "--key", "1"]));
        assert!(needs_person(&["allow", "Dev"]));
        assert!(needs_person(&["seen", "0"]));
    }
}

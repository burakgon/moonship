//! The conversations agents keep on this computer, listed and resumed:
//! read here, where their files are, outside the Core, which tells only
//! which of its Terminals hold which and opens the one that resumes one.
use super::exchange;
use crate::agents::Agent;
use crate::chat::js::J;
use crate::conversations::{self, Conversation, Elsewhere};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

/// `projects conversations`: every agent's here, newest first, each one
/// open in a Terminal here with that Terminal.
pub(super) fn list(mut stream: UnixStream) -> Result<String, String> {
    let (held, others) = held(&mut stream)?;
    let (all, unread) = conversations::list(&others);
    let chats: Vec<&str> = crate::chat::agents().into_iter().filter(|agent| crate::chat::resumes_as_chat(agent)).collect();
    let told: Vec<String> = all.iter().map(|c| c.json(chats.contains(&c.agent), terminal_of(&held, c, &others))).collect();
    Ok(format!(r#"{{"version":1,"conversations":[{}]{}}}"#, told.join(","), whose(&others, &unread)))
}

/// Whose conversations an answer was looked through for, and of whom something
/// was there that could not be read.
fn whose(others: &[Elsewhere], unread: &conversations::Unread) -> String {
    let agents = conversations::looked_through(others, unread);
    format!(r#"{},"agents":{}"#, conversations::unread_told(unread, &agents), agents.text())
}

/// `projects conversations --with WORDS [--in FOLDER]… [--from N]`: those
/// whose messages have the words, newest first, each with the messages
/// that have them; read for a few seconds once they are listed, from the
/// `N`th, and told with how far it read of how many, at least one further,
/// so that the asker asks on from there; and with whose conversations it
/// read.
pub(super) fn with_words(mut stream: UnixStream, args: &[&str]) -> Result<String, String> {
    const USE: &str = "Use projects conversations --with WORDS [--in FOLDER]... [--from N].";
    let [words, rest @ ..] = args else { return Err(USE.into()) };
    if words.trim().is_empty() || words.len() > 1000 || words.chars().any(char::is_control) {
        return Err("Type the words to find on one line, up to 1,000 characters.".into());
    }
    let (mut folders, mut from) = (Vec::new(), 0);
    for pair in rest.chunks(2) {
        match pair {
            ["--in", folder] if folder.starts_with('/') && folders.len() < 64 => folders.push((*folder).to_owned()),
            ["--from", n] => from = n.parse().map_err(|_| USE.to_owned())?,
            _ => return Err(USE.into()),
        }
    }
    let (held, others) = held(&mut stream)?;
    let chats: Vec<&str> = crate::chat::agents().into_iter().filter(|agent| crate::chat::resumes_as_chat(agent)).collect();
    let words = conversations::said::Words::of(words);
    let searched = conversations::said::search(&others, &words, &folders, from, std::time::Duration::from_millis(2500));
    let told: Vec<String> = searched.found.iter().map(|(c, hits)| conversations::said::json(c, chats.contains(&c.agent), terminal_of(&held, c, &others), hits)).collect();
    Ok(format!(r#"{{"version":1,"read":{},"of":{},"conversations":[{}]{}}}"#, searched.read, searched.of, told.join(","), whose(&others, &searched.unread)))
}

/// `projects conversation AGENT ID [through PROFILE]|TERMINAL`: a look at one
/// before it goes on, or at the one a Terminal here holds: which it is, its
/// first message and the last ones, the files changed in it, since when it
/// goes, how much was said, the file its agent keeps it in, and the command
/// that resumes it in any terminal of this computer.
pub(super) fn look(mut stream: UnixStream, which: &[&str]) -> Result<String, String> {
    let (held, others) = held(&mut stream)?;
    let found = match which {
        [agent, id, through @ ..] if conversations::can_be(agent, id) && matches!(through, [] | ["through", _]) => {
            let account = Account::of(agent, id, through)?;
            found(agent, id, account.as_ref(), &others)?
        }
        [terminal] => {
            let terminal: u32 = terminal.parse().map_err(|_| "Give the number of a Terminal, or an agent and the id of one of its conversations.")?;
            of_terminal(&held, terminal, &others)?
        }
        _ => return Err(NAME_ONE.into()),
    };
    let look = conversations::look::look(&found).map_err(|e| conversations::unread(&crate::store::words(&e)))?;
    Ok(look.json(&found, &others))
}

/// `projects conversation-read AGENT:SESSION`: what was said in one, for another
/// computer (`chat::by_name`).
pub(super) fn read(mut stream: UnixStream, args: &[&str]) -> Result<String, String> {
    let (held, others) = held(&mut stream)?;
    crate::chat::by_name::answer(args, &Here { held, others })
}

/// The conversation Terminal `terminal` holds, as its agent keeps it, or as the
/// journal of its chat has it where that agent's own records are not read, or
/// have nothing of it.
fn of_terminal(held: &[Held], terminal: u32, others: &[Elsewhere]) -> Result<Conversation, String> {
    let mut mine: Vec<&Held> = held.iter().filter(|held| held.terminal == terminal).collect();
    let agent = mine.iter().find(|held| !held.agent.is_empty()).ok_or_else(|| if mine.is_empty() { format!("Terminal {terminal} holds no conversation.") } else { NOTHING_SAID.into() })?.agent.as_str();
    // A chat is found by its own name as well: where its agent has all that was
    // said, and what it is resumed by, it is asked for by what that calls it.
    if !conversations::told_by_chats(agent) {
        mine.sort_by_key(|held| held.agent.is_empty());
    }
    let mut unread = None;
    for held in mine {
        match held.kept(agent, others) {
            Ok(Some(kept)) => return Ok(kept),
            Ok(None) => {}
            Err(why) => unread = Some(why),
        }
    }
    Err(unread.unwrap_or_else(|| NOTHING_SAID.into()))
}

/// Whose conversation is meant: more than one account may have one by its name,
/// as a copy that a person made of its file has.
struct Account<'a> {
    /// The profile it goes on through: none where its agent goes on as it is
    /// installed.
    profile: &'a str,
    /// The folder that has the agent keep its own in, where that is not its
    /// usual one.
    folder: Option<PathBuf>,
}

impl<'a> Account<'a> {
    /// The one that `through PROFILE` names, if anything does; with a name that
    /// is empty the usual folder of its agent, as a conversation is told that
    /// has no profile. A chat is known from its own journal, whoever has it.
    fn of(agent: &str, id: &str, through: &[&'a str]) -> Result<Option<Self>, String> {
        let Some(&profile) = through.last().filter(|_| !crate::chat::journal::valid(id)) else { return Ok(None) };
        if profile.is_empty() {
            return Ok(Some(Account { profile, folder: None }));
        }
        let known = crate::profiles::read().known(profile).filter(|known| known.agent.chat_name() == agent);
        let known = known.ok_or_else(|| format!("There is no profile called {profile} on this computer."))?;
        known.reads()?;
        Ok(Some(Account { profile, folder: known.keeps() }))
    }
}

/// The conversation `id` of `agent`, of `account` where one is named: as it is
/// by now, where it went on in another folder as a copy.
fn found(agent: &str, id: &str, account: Option<&Account>, others: &[Elsewhere]) -> Result<Conversation, String> {
    let find = |id: &str| match account {
        Some(account) => conversations::find_kept_in(agent, id, others, account.folder.as_deref()),
        None => conversations::find(agent, id, others),
    };
    let now = conversations::moved::now(agent, id);
    let mut found = now.as_deref().map(find).transpose()?.flatten();
    // In another account it went nowhere.
    if found.is_none() && (now.is_none() || account.is_some()) {
        found = find(id)?;
    }
    found.ok_or_else(|| conversations::GONE.into())
}

/// Why one that is open has nothing to be told of: its agent keeps it once
/// something was said.
const NOTHING_SAID: &str = "Nothing was said in this conversation yet.";

/// `projects conversation-delete AGENT ID [through PROFILE]`: deletes one for
/// good, which only a person does: not one that is open here, nor one that runs
/// elsewhere, nor one that several accounts have, before it is said whose. What
/// is of it alone goes to the Trash of this computer.
pub(super) fn delete(mut stream: UnixStream, agent: &str, id: &str, through: &[&str]) -> Result<String, String> {
    if !conversations::can_be(agent, id) {
        return Err(NAME_ONE.into());
    }
    super::granted_here(&stream, false, "conversation-access")?;
    let account = Account::of(agent, id, through)?;
    let (held, others) = held(&mut stream)?;
    let found = found(agent, id, account.as_ref(), &others)?;
    if account.is_none() && let Some(home) = conversations::home_of(&found, &others) {
        let more = conversations::others_by_that_name(found.agent, &found.id, &home, &others);
        if !more.is_empty() {
            return Err(conversations::deleting::whose(&[&[found.profile.clone()][..], &more].concat()));
        }
    }
    if terminal_of(&held, &found, &others).is_some() {
        return Err(conversations::deleting::OPEN.into());
    }
    if found.running {
        return Err(conversations::deleting::RUNNING.into());
    }
    // The chats that have the one of another account open.
    let theirs = held.iter().filter(|held| held.names(found.agent, &found.id)).map(|held| held.terminal);
    let theirs: Vec<&str> = theirs.flat_map(|terminal| held.iter().filter(move |held| held.terminal == terminal && held.agent.is_empty()).map(|held| held.id.as_str())).collect();
    let left = conversations::deleting::delete(&found, &others, &theirs, crate::review::files::throw_away)?;
    let left: Vec<J> = left.iter().map(|path| J::from(&path.to_string_lossy().into_owned())).collect();
    let told = J::obj().with("version", 1u64).with("deleted", found.title.as_str());
    Ok(if left.is_empty() { told } else { told.with("left", J::Arr(left)) }.text())
}

/// What is said of an agent whose conversations are not kept here, or of an
/// id that is none.
const NAME_ONE: &str = "Name claude, codex, pi, opencode or antigravity, and the id of one of its conversations.";

/// How one is to go on: the words after its id.
pub(super) struct How<'a> {
    chat: bool,
    /// An agent that sleeps in it stays asleep, as a task leaves it.
    asleep: bool,
    /// `through PROFILE`, if whose it is was said.
    through: &'a [&'a str],
}

impl<'a> How<'a> {
    /// `[chat [asleep]] [through PROFILE]`.
    pub(super) fn of(words: &'a [&'a str]) -> Option<Self> {
        let at = words.iter().position(|word| *word == "through").unwrap_or(words.len());
        let (form, through) = words.split_at(at);
        let how = How { chat: !form.is_empty(), asleep: form.len() == 2, through };
        (matches!(form, [] | ["chat"] | ["chat", "asleep"]) && matches!(through, [] | [_, _])).then_some(how)
    }
}

/// `projects resume AGENT ID [chat [asleep]] [through PROFILE]`: the Terminal
/// that has it, if one has it already, or a new one that resumes it, in its own
/// folder: that of the account named, where several have one by its name. A
/// chat known from its journal alone opens again as that chat, to be read
/// also where its agent is not here any more. An agent that sleeps in it is
/// woken in its Terminal, unless who asks leaves it `asleep`, as a task does.
/// Nothing the caller says of it is taken but which it is: all else is
/// looked up again, now.
pub(super) fn resume(mut stream: UnixStream, agent: &str, id: &str, how: &How) -> Result<String, String> {
    if !conversations::can_be(agent, id) {
        return Err(NAME_ONE.into());
    }
    let (chat, wakes) = (how.chat, !how.asleep);
    let account = Account::of(agent, id, how.through)?;
    let (held, others) = held(&mut stream)?;
    let found = found(agent, id, account.as_ref(), &others)?;
    let id = found.id.as_str();
    // Whose was not said: one that is open is the one that is meant.
    let there = if account.is_some() || found.only_here() { there(&held, &found, &others) } else { held.iter().find(|held| held.names(agent, id)) };
    if let Some(there) = there {
        let terminal = there.terminal;
        if there.asleep && wakes {
            exchange(&mut stream, false, &["wake-now", &terminal.to_string()])?;
        }
        return Ok(format!(r#"{{"version":1,"terminal":{terminal},"open":true}}"#));
    }
    if !Path::new(&found.folder).is_dir() {
        return Err(conversations::gone(&found.folder));
    }
    if found.running {
        return Err(conversations::RUNNING.into());
    }
    // Kept in a profile's own folder, it goes on through that profile: the
    // one that was named, where several have that folder.
    let profile = account.as_ref().map_or(found.profile.as_str(), |account| account.profile);
    let through = if profile.is_empty() { Vec::new() } else { vec!["through", profile] };
    if found.only_here() {
        let args = [&["resumed", agent, id, &found.folder, "journal"], &through[..]].concat();
        return exchange(&mut stream, false, &args).map_err(|reason| if reason == super::UNKNOWN { OLDER.into() } else { reason });
    }
    if !conversations::installed(agent) {
        return Err(conversations::not_installed(agent));
    }
    if chat && !crate::chat::resumes_as_chat(agent) {
        return Err(conversations::not_as_chat(agent));
    }
    if chat && !crate::chat::agents().contains(&agent) {
        return Err(crate::chat::refused(agent));
    }
    let mut args = vec!["resumed", agent, id, &found.folder];
    args.extend(chat.then_some("chat"));
    args.extend(through);
    exchange(&mut stream, false, &args)
}

/// Why a chat known from its journal is not opened where the Core that runs
/// is of a version before that.
const OLDER: &str = "Update Moonship on the computer this chat was had on to open it again.";

/// A Terminal, the agent in it and the conversation it holds: of a chat,
/// also the chat itself, for any agent.
#[derive(Debug, PartialEq)]
struct Held {
    terminal: u32,
    agent: String,
    id: String,
    /// It sleeps, and has its conversation still: opened a second time, two
    /// programs would write in it once it wakes.
    asleep: bool,
    /// The folder its agent keeps its own in: none where nobody can tell.
    home: Option<PathBuf>,
}

impl Held {
    /// Whether it is by this name that it has a conversation: another account
    /// may have one by the same.
    fn names(&self, agent: &str, id: &str) -> bool {
        self.id == id && (self.agent == agent || self.agent.is_empty())
    }

    /// The one of `agent` that it has, as the account it is in keeps it.
    fn kept(&self, agent: &str, others: &[Elsewhere]) -> Result<Option<Conversation>, String> {
        let theirs = self.home.as_deref().map(|home| conversations::find_kept_in(agent, &self.id, others, Some(home))).transpose()?.flatten();
        if theirs.is_some() { Ok(theirs) } else { conversations::find(agent, &self.id, others) }
    }
}

/// The folders the profiles of this computer have their agents keep their
/// conversations in, as the Core knows them.
pub(super) fn homes(stream: &mut UnixStream) -> Result<Vec<Elsewhere>, String> {
    held(stream).map(|(_, others)| others)
}

/// Which conversation each Terminal here holds, with its agent: in an
/// agent's own program, as its programs told, also while that sleeps, or in a
/// chat, as the chat's file says. And the folders the profiles of this
/// computer have their agents keep their own in, as the Core reads them.
fn held(stream: &mut UnixStream) -> Result<(Vec<Held>, Vec<Elsewhere>), String> {
    let text = exchange(stream, false, &["holding"])?;
    let told = J::parse(&text).ok_or(super::UPDATE)?;
    let terminal = |item: &J| item.num("terminal").filter(|n| *n >= 1.0 && *n <= f64::from(u32::MAX)).map(|n| n as u32);
    let folder = |item: &J| item.str("home").map(Path::new).filter(|folder| folder.is_absolute()).map(Path::to_owned);
    // A Core of before says neither of the two.
    let by = |item: &J, agent: &str| {
        let pid = item.num("pid").filter(|pid| *pid >= 1.0 && *pid <= f64::from(i32::MAX))?;
        crate::profiles::kept_by_program(Agent::offered(agent)?, pid as crate::sys::Pid)
    };
    let home = |item: &J, agent: &str| folder(item).or_else(|| by(item, agent));
    let mut held = Vec::new();
    for item in told.arr("held") {
        if let (Some(terminal), Some(agent), Some(id)) = (terminal(item), item.str("agent"), item.str("id")) {
            held.push(Held { terminal, agent: agent.to_owned(), id: id.to_owned(), asleep: item.flag("asleep"), home: home(item, agent) });
        }
    }
    for item in told.arr("chats") {
        let Some(chat) = item.str("chat").filter(|chat| crate::chat::journal::valid(chat)) else { continue };
        let Some(terminal) = terminal(item) else { continue };
        held.push(Held { terminal, agent: String::new(), id: chat.to_owned(), asleep: false, home: None });
        held.extend(crate::chat::journal::session(chat).map(|(agent, id)| Held { terminal, home: home(item, &agent), agent, id, asleep: false }));
    }
    let others = told.arr("homes").iter().filter_map(|item| Some(Elsewhere { profile: item.str("profile")?.to_owned(), agent: item.str("agent")?.to_owned(), folder: folder(item)? }));
    Ok((held, others.collect()))
}

/// The same for the program of a chat, which asks the Core beside it: nothing
/// is known where that does not answer.
#[derive(Debug, Default)]
pub(crate) struct Here {
    held: Vec<Held>,
    pub(crate) others: Vec<Elsewhere>,
}

impl Here {
    pub(crate) fn look() -> Here {
        super::turning::with_core(held).map(|(held, others)| Here { held, others }).unwrap_or_default()
    }

    /// The Terminal that has the conversation `id` of `agent`, or the chat of
    /// that id.
    pub(crate) fn terminal(&self, agent: &str, id: &str) -> Option<u32> {
        self.held.iter().find(|held| held.names(agent, id)).map(|held| held.terminal)
    }

    /// That conversation as its agent keeps it: the one of that Terminal's
    /// account, where several have one by its name. Why, where it cannot be
    /// told now whether it is there.
    pub(crate) fn kept(&self, agent: &str, id: &str) -> Result<Option<Conversation>, String> {
        let held = self.held.iter().find(|held| held.names(agent, id));
        held.map_or_else(|| conversations::find(agent, id, &self.others), |held| held.kept(agent, &self.others))
    }

    /// The conversations of `agent` that Terminals here have, whose names begin
    /// so.
    pub(crate) fn beginning<'a>(&'a self, agent: &'a str, begins: &'a str) -> impl Iterator<Item = &'a str> {
        self.held.iter().filter(move |held| held.agent == agent && held.id.starts_with(begins)).map(|held| held.id.as_str())
    }

    #[cfg(test)]
    pub(crate) fn of(held: &[(u32, &str, &str)]) -> Here {
        let held = held.iter().map(|(terminal, agent, id)| Held { terminal: *terminal, agent: (*agent).to_owned(), id: (*id).to_owned(), asleep: false, home: None });
        Here { held: held.collect(), others: Vec::new() }
    }
}

/// What has `c` here, and not another account's conversation by its name: that
/// is a copy a person made, which goes on for itself. Where nobody can tell
/// whose it is it counts as this one, so that none is ever opened twice.
fn there<'a>(held: &'a [Held], c: &Conversation, others: &[Elsewhere]) -> Option<&'a Held> {
    let named: Vec<&Held> = held.iter().filter(|held| held.names(c.agent, &c.id)).collect();
    if named.is_empty() {
        // A chat known from its journal alone goes on with what its agent calls
        // by another name: that may be open in the agent's own program.
        let (session, own) = conversations::goes_on_with(c, others)?;
        let its = |held: &&Held| held.names(c.agent, &session) && held.home.as_deref().zip(own.as_deref()).is_none_or(|(theirs, own)| crate::agents::same(theirs, own));
        return held.iter().find(its);
    }
    let own = conversations::home_of(c, others);
    let known = |held: &Held| held.home.clone().zip(own.clone());
    let its = named.iter().find(|held| known(held).is_some_and(|(theirs, own)| !conversations::two_of_one_name(c.agent, &c.id, &own, &theirs)));
    its.or_else(|| named.iter().find(|held| known(held).is_none())).copied()
}

fn terminal_of(held: &[Held], c: &Conversation, others: &[Elsewhere]) -> Option<u32> {
    there(held, c, others).map(|held| held.terminal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_after_an_id_say_how_it_goes_on_and_whose_it_is() {
        let how = |words: &[&str]| How::of(words).map(|how| (how.chat, how.asleep, how.through.last().map(|profile| (*profile).to_owned())));
        assert_eq!((how(&[]), how(&["chat"]), how(&["chat", "asleep"])), (Some((false, false, None)), Some((true, false, None)), Some((true, true, None))));
        assert_eq!(how(&["through", "claude@home"]), Some((false, false, Some("claude@home".into()))));
        assert_eq!(how(&["chat", "through", ""]), Some((true, false, Some(String::new()))));
        assert_eq!(how(&["chat", "asleep", "through", "claude"]), Some((true, true, Some("claude".into()))));
        for unknown in [&["asleep"][..], &["terminal"], &["through"], &["chat", "through"], &["through", "claude", "chat"], &["chat", "chat"]] {
            assert_eq!(how(unknown), None, "{unknown:?}");
        }
    }

    /// Three accounts have one by the same name; `work` is known to be open in 1.
    #[test]
    fn a_terminal_has_the_one_of_its_own_account_and_where_nobody_can_tell_any() {
        let id = "6f1d3c2a-8b4e-4f5a-9c7d-0e1f2a3b4c5d";
        let place = std::env::temp_dir().join(format!("ms-whose-{}", std::process::id()));
        let line = r#"{"type":"user","cwd":"/w/orbit","message":{"role":"user","content":"A game studio"}}"#;
        let others = ["work", "home"].map(|name| {
            let folder = place.join(name);
            std::fs::create_dir_all(folder.join("projects/-w-orbit")).unwrap();
            std::fs::write(folder.join(format!("projects/-w-orbit/{id}.jsonl")), format!("{line}\n")).unwrap();
            Elsewhere { profile: format!("claude@{name}"), agent: "claude".into(), folder }
        });
        let [work, home] = ["work", "home"].map(|name| conversations::find_kept_in("claude", id, &others, Some(&place.join(name))).unwrap().unwrap());
        let held = |terminal: u32, home: Option<&str>| Held { terminal, agent: "claude".into(), id: id.into(), asleep: false, home: home.map(|name| place.join(name)) };
        let at = |held: &[Held]| [&work, &home].map(|c| terminal_of(held, c, &others));
        assert_eq!(at(&[held(1, Some("work"))]), [Some(1), None]);
        assert_eq!(at(&[held(1, Some("work")), held(2, Some("home"))]), [Some(1), Some(2)]);
        // Of a program whose account nobody can tell it may be either: what is
        // known goes before it.
        assert_eq!(at(&[held(3, None)]), [Some(3), Some(3)]);
        assert_eq!(at(&[held(3, None), held(1, Some("work"))]), [Some(1), Some(3)]);
        // One whose folder has none by that name is no more certain.
        assert_eq!(at(&[held(4, Some("new"))]), [Some(4), Some(4)]);
        assert_eq!(at(&[Held { id: "other".into(), ..held(5, None) }]), [None, None]);
        std::fs::remove_dir_all(&place).unwrap();
    }

    /// What it goes on with may be open in its agent's own program, which writes
    /// in it: no second one is to be started. What another account has by that
    /// name is another.
    #[test]
    fn a_chat_known_from_its_journal_alone_is_open_where_its_conversation_is() {
        let place = std::env::temp_dir().join(format!("ms-open-there-{}", std::process::id()));
        std::fs::create_dir_all(&place).unwrap();
        let id = "00112233445566778899aabbccddeeff";
        let journal = place.join(format!("{id}.jsonl"));
        std::fs::write(&journal, "{\"agent\":\"opencode\",\"folder\":\"/w/orbit\",\"session\":\"ses_1\"}\n").unwrap();
        let others = [Elsewhere { profile: "opencode@work".into(), agent: "opencode".into(), folder: place.join("work") }];
        let at = |held: &[Held], profile: &str| {
            let (title, folder) = ("Mend the parser".into(), "/w/orbit".into());
            let c = Conversation { agent: "opencode", id: id.into(), title, folder, branch: String::new(), used: 1, running: false, profile: profile.into(), file: Default::default(), journal: Some(journal.clone()) };
            terminal_of(held, &c, &others)
        };
        let held = |terminal: u32, id: &str, home: Option<&str>| Held { terminal, agent: "opencode".into(), id: id.into(), asleep: false, home: home.map(|name| place.join(name)) };
        assert_eq!([at(&[held(1, "ses_1", None)], ""), at(&[held(1, "ses_2", None)], "")], [Some(1), None]);
        assert_eq!(at(&[held(1, "ses_1", Some("home"))], "opencode@work"), None);
        assert_eq!(at(&[held(1, "ses_1", Some("home")), held(2, "ses_1", Some("work"))], "opencode@work"), Some(2));
        // The chat itself goes before all of these.
        assert_eq!(at(&[held(1, "ses_1", None), Held { agent: String::new(), ..held(3, id, None) }], ""), Some(3));
        std::fs::remove_dir_all(&place).unwrap();
    }
}

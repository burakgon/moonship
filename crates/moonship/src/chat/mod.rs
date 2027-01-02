//! `moonship chat`: a conversation with an agent, held by the program of a
//! Terminal and drawn by windows and phones (CONTRACT.md). The program
//! starts the agent without its interface, keeps the conversation in a
//! journal and serves it on a socket of its own; the same command reads,
//! sends, stops and answers from a script.

/// What is said of an answer read aloud (0.52).
pub(crate) mod aloud;
mod asked;
mod beside;
pub(crate) mod by_name;
pub mod diff;
mod drive;
/// The id of the step a new workspace's setup is in a chat.
pub use drive::fields::Works;
pub use drive::follow::goes::{Came, goes, is_there};
pub use brief::moved as moved_brief;
pub use drive::claude::{as_it_was, kept_in as claude_record, own_folder as claude_home, whole as claude_copies};
pub use drive::same_folder;
pub(crate) use unsent::state as state_folder;
/// The end of the words where all is as it was.
pub use drive::open::NOTHING as NOTHING_CHANGED;
pub use drive::pi::copy::undone as pi_copy_undone;
pub use drive::pi::file::file_there as pi_file;
pub use drive::setup::STEP as SETUP_STEP;
/// What a setup runs and says of itself, in a chat and in a Terminal alike.
pub(crate) use drive::setup::Plan as SetupPlan;
/// What a chat says of going back in a Terminal, and the button beside why
/// it did not: the window reads both.
pub(crate) use drive::open;
/// What an agent that is given words alone is told of a file.
pub(crate) use drive::path_words;
/// The card of what a Helper asks, in the chat whose agent began it.
pub(crate) use drive::helper::asks as helper_asks;
/// What speaks with Codex's shared server, which `usage` asks too.
pub(crate) use drive::claude::{filler, narration::narrates};
/// The words of a message as Pi writes it down.
pub(crate) use drive::pi::file::words;
/// What stands in the field of Claude Code's prompt, as its screen shows it.
pub(crate) use drive::prompt;
pub(crate) use drive::socket::Socket;
mod holds;
mod host;
pub use host::session_of;
pub use talk::is_full;
/// What a conversation says that goes on on another computer to whoever carries
/// it there (0.52).
pub(crate) use host::{MOVED_ON, STAYS};
pub mod failed;
pub(crate) mod form;
mod found;
mod given;
mod lost;
mod naming;
mod sending;
pub(crate) mod journal;
pub mod js;
pub mod pictures;
pub(crate) mod paths;
mod play;
/// What a program printed, in its colours and without a code (0.51).
pub(crate) mod printed;
pub(crate) mod pulls;
pub(crate) mod ran;
pub(crate) mod reason;
/// Keys and passwords given beside a conversation (0.52).
pub(crate) mod secrets;
pub(crate) mod several;
mod show;
mod signs;
/// Why a message was not sent, as it is shown (0.29).
pub use show::refusal;
pub(crate) mod spoken;
mod talk;
mod telling;
pub mod checkpoint;
mod tried;
mod turns;
mod kept;
mod kin;
pub(crate) use kin::began_at;
pub mod media;
pub mod mended;
/// A person's messages in a line each, with what came of them (0.52).
pub(crate) mod outline;
/// What the Core tells the program that keeps the files of agents at work in
/// Terminals, and whether such work was left without an end.
pub(crate) use kept::beside::{Told as AtWork, left_open};
pub mod unseen;
mod typed;
mod unsent;
pub(crate) mod visuals;
pub(crate) mod left;
mod went;
mod whole;
mod brief;
pub(crate) mod carry;
/// How a conversation goes on where the Core opens a copy of it (0.52).
pub(crate) use carry::{As as CarriedAs, already as carried_already};
mod copy;
mod export;
/// What a message, and a draft's words or quotes, may say (0.29: the
/// window holds quotes to it).
pub use talk::{PAGE_MAX, TEXT_MAX};
/// Who sent a message the person did not write (0.29).
pub use talk::{part_of, sender};
/// Whether another conversation with the agent began at an item.
pub use talk::{OTHER, begins};
/// What a request is known by, and what a message with no words is told: a
/// window asks so whether one it sent before was taken.
pub use talk::{NO_WORDS, RESTARTED, valid_key};
pub mod trust;

use crate::projects::begin::{first, place};
use js::J;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};


const USAGE: &str = "moonship chat --agent claude|codex|pi|opencode|antigravity|gemini|… [--model M] [--effort E] [--mode M] [--resume SESSION] [--from CHAT --at ITEM [--as side|own|continue] [--draft TEXT]] [--first TEXT]
       moonship chat --open CHAT
       moonship chat --play FILE
       moonship chat list | read ID [--since] [--json] | read AGENT:SESSION [--all] [--since] [--json]
       moonship chat send ID [--wait] [--json] TEXT|- | give TERMINAL [--by NAME] TEXT|- | stop ID | resume ID | go-on ID [off] | answer ID ASK CHOICE
       moonship chat form ID terminal|chat | continue TERMINAL | connect ID | follow TERMINAL | keep AGENT SESSION
       moonship chat rewind ID MESSAGE [--files] | undo ID | turns ID | carry --ask COMPUTER [--why TEXT]
       moonship chat brief ID [--since] | export ID [--as page|markdown] [--thoughts] [FILE|-]
       moonship chat show FILE|- [--title WORDS] [--json]";

/// The agents a chat can be held with, by the names clients use: those of
/// before 0.29 in their order, then Pi, then every one that speaks ACP
/// (`agents::acp`), each once.
fn known() -> impl Iterator<Item = &'static str> {
    const FIRST: [&str; 4] = ["claude", "antigravity", "codex", "pi"];
    let spoken = crate::agents::OFFERED.into_iter().filter(|agent| crate::agents::acp::start(*agent).is_some()).map(crate::agents::Agent::chat_name).filter(|name| !FIRST.contains(name));
    FIRST.into_iter().chain(spoken)
}

/// The agent a chat names, as Moonship knows it.
fn agent_of(name: &str) -> Option<crate::agents::Agent> {
    crate::agents::OFFERED.into_iter().find(|agent| agent.chat_name() == name)
}

/// `chat:claude` and the like, wherever a client names the agent to start:
/// the agent named, as a chat. The one place such a name is read.
pub fn named(word: &str) -> Option<&'static str> {
    let name = word.strip_prefix("chat:")?;
    known().find(|agent| *agent == name)
}

/// Whether its program is on this computer.
fn installed(agent: &str) -> bool {
    agent_of(agent).is_some_and(|agent| crate::directory::program(agent.name()).is_some())
}

/// The agents this computer can talk with in a chat: those installed here
/// (`chatAgents` of `projects list`).
pub fn agents() -> Vec<&'static str> {
    known().filter(|agent| installed(agent)).collect()
}

/// What an agent is called, by its name as a chat.
pub fn title(agent: &str) -> &'static str {
    agent_of(agent).map_or("Agent", crate::agents::Agent::title)
}

/// Why a chat with `agent` is not started here, in plain words.
pub fn refused(agent: &str) -> String {
    format!("{} is not installed on this computer, so it cannot start as a chat.", title(agent))
}

/// Whether `id` can name a conversation of `agent` to go on with: Claude
/// Code's, Codex's and Pi's are UUIDs, OpenCode's its own.
pub fn session_id(agent: &str, id: &str) -> bool {
    match agent {
        "opencode" => crate::resume::opencode_session(id),
        _ => crate::resume::uuid(id),
    }
}

/// Whether a chat of `agent` can go on in its Terminal, the same
/// conversation (each with a driver whose `terminal` gives its program):
/// an agent that speaks only ACP cannot, so nothing offers it.
pub fn goes_on_in_terminal(agent: &str) -> bool {
    matches!(agent, "claude" | "codex" | "pi")
}

/// The conversation a Pi in a Terminal goes on with, as Pi itself tells
/// how to resume it (OSC 7577): `pi --session ID`, before that where it
/// keeps its own and its conversations, if not in the usual places, and
/// after it what of its own words it was started with that it would be
/// resumed with too (its `RESUME_FLAGS`: tools, extensions, prompts, themes,
/// approvals), as Moonship's own `moonship agent pi` starts it. Its file is
/// read, never run: what is trusted to run again after a reboot is
/// `resume::trusted`'s to say.
pub fn pi_session(argv: &[String]) -> Option<&str> {
    pi_words(argv).map(|(_, session)| session)
}

/// The same of the Pi in process `pid`, where its file is read: that is
/// looked for where the process's variables say, so none is told of a Pi
/// that keeps it elsewhere, as one does that was given its folder as a word.
pub fn pi_told(pid: crate::sys::Pid, argv: &[String]) -> Option<&str> {
    let (places, session) = pi_words(argv)?;
    places.iter().all(|[what, folder]| drive::pi::file::stands(pid, what, folder)).then_some(session)
}

/// Where the Pi of `argv` says that it keeps what, flag by flag, and its
/// conversation.
fn pi_words(argv: &[String]) -> Option<(&[[String; 2]], &str)> {
    let (_, words) = argv.split_first().filter(|(first, _)| *first == "pi" || first.starts_with('/') && first.rsplit('/').next() == Some("pi"))?;
    let (pairs, _) = words.as_chunks();
    let places = &pairs[..pairs.iter().take_while(|[flag, _]| matches!(flag.as_str(), "--agent-dir" | "--session-dir")).count()];
    match &words[2 * places.len()..] {
        [how, session, ..] if how == "--session" && crate::resume::uuid(session) => Some((places, session)),
        _ => None,
    }
}

/// What a chat is told at its start of the model and effort chosen, as
/// `moonship chat` takes them.
pub fn told(choice: &crate::models::Choice) -> Vec<String> {
    let mut told = Vec::new();
    // No model said on purpose is said as an empty word.
    if choice.none || !choice.model.is_empty() {
        told.extend(["--model".to_owned(), choice.model.clone()]);
        if !choice.effort.is_empty() {
            told.extend(["--effort".to_owned(), choice.effort.clone()]);
        }
    }
    if crate::models::mode_told(&choice.mode) {
        told.extend(["--mode".to_owned(), choice.mode.clone()]);
    }
    told
}

/// Whether a conversation of `agent` held in its own program can go on as
/// a chat: the one place this is decided. Who lists conversations is told
/// it with each, so that a window or a phone need not know the rule of the
/// computer it looks at.
pub fn resumes_as_chat(agent: &str) -> bool {
    matches!(agent, "claude" | "codex" | "pi" | "opencode")
}

/// The program of a Terminal a client named as `chat:AGENT`, alone or with
/// the model and effort chosen (`--model M [--effort E]`), a conversation to
/// go on with (`--resume ID`) and its first words (`--first TEXT`):
/// `moonship chat --agent AGENT`, the words taken literally. None for any
/// other program.
pub fn program_of(exe: &str, argv: &[String]) -> Option<Result<Vec<String>, String>> {
    let agent = named(argv.first()?)?;
    if !agents().contains(&agent) {
        return Some(Err(refused(agent)));
    }
    let mut program: Vec<String> = [exe, "chat", "--agent", agent].map(str::to_owned).to_vec();
    let wrong = || Some(Err(format!("Name {} alone, or with --model, --effort, --mode, --resume and --first and the first words.", argv[0])));
    let mut rest = &argv[1..];
    let mut choice = crate::models::Choice::default();
    for (name, value) in [("--model", &mut choice.model), ("--effort", &mut choice.effort)] {
        if let [flag, chosen, more @ ..] = rest
            && flag == name
        {
            value.clone_from(chosen);
            rest = more;
        }
    }
    if choice != crate::models::Choice::default() && !crate::models::told(&choice.model, &choice.effort) {
        return wrong();
    }
    // The mode a scheduled run starts it in.
    if let [flag, mode, more @ ..] = rest
        && flag == "--mode"
        && crate::models::mode_told(mode)
    {
        choice.mode.clone_from(mode);
        rest = more;
    }
    program.extend(told(&choice));
    if let [flag, id, more @ ..] = rest
        && flag == "--resume"
    {
        if !resumes_as_chat(agent) || !session_id(agent, id) {
            return wrong();
        }
        program.extend([flag.clone(), id.clone()]);
        rest = more;
    }
    // A copy of a chat of this computer up to an answer: a fork, or a side
    // question (0.29).
    if let [from, chat, at, item, more @ ..] = rest
        && from == "--from"
        && at == "--at"
    {
        let continues = matches!(more, [flag, what, ..] if flag == "--as" && (what == "continue" || what == copy::HERE));
        if !(forks(agent) || continues) || !journal::valid(chat) || !item_id(item) {
            return wrong();
        }
        program.extend([from.clone(), chat.clone(), at.clone(), item.clone()]);
        rest = more;
        if let [flag, what, more @ ..] = rest
            && flag == "--as"
        {
            // Whether the chat is kept here, its program finds: the Core
            // may keep its state elsewhere than the programs it starts.
            if !COPIES.contains(&what.as_str()) {
                return wrong();
            }
            program.extend([flag.clone(), what.clone()]);
            rest = more;
        }
    }
    match rest {
        [] => {}
        // The words as they are, even "-".
        [flag, text] if flag == "--first" && !text.trim().is_empty() && text.len() <= talk::TEXT_MAX => {
            program.extend([flag.clone(), text.clone()]);
        }
        // Words for the field of a copy, unsent: a side question's quote.
        [flag, text] if flag == "--draft" && program.iter().any(|word| word == "--from") && !text.trim().is_empty() && text.len() <= talk::TEXT_MAX => {
            program.extend([flag.clone(), text.clone()]);
        }
        _ => return wrong(),
    }
    Some(Ok(program))
}

/// Whether a chat with `agent` can begin as a copy of another up to an
/// answer: the one place this is decided. Any agent continues another's.
pub fn forks(agent: &str) -> bool {
    matches!(agent, "claude" | "codex" | "pi")
}

/// The copy of another chat a new one begins as, if it does. It goes on
/// with the model and the effort that chat has, unless its start says
/// others.
fn copy_of(new: &mut New, chat: &str, folder: &mut String) -> Result<Option<copy::Copy>, String> {
    let Some((from, at, how)) = new.from.as_deref() else { return Ok(None) };
    if from.is_empty() || at.is_empty() {
        return Err("--from names a chat and --at an item of it.".into());
    }
    let mut copy = copy::of(from, at, how.as_deref(), new.agent, chat, folder)?;
    if let Some(copy) = &mut copy {
        copy.draft = new.draft.clone().filter(|draft| !draft.trim().is_empty() && draft.len() <= talk::TEXT_MAX);
        if new.model.is_none() && new.effort.is_none() {
            (new.model, new.effort) = copy.chosen();
        }
    }
    Ok(copy)
}

/// How a chat begins as a copy of another: a side question beside it, a
/// fork in a workspace of its own, another agent continuing it. A plain
/// fork says none.
const COPIES: [&str; 4] = ["side", "own", "continue", copy::HERE];

/// An item's id as a chat makes them: letters, digits, `.`, `_`, `-`.
fn item_id(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

/// Lets go of conversations whose tab closed more than 30 days ago, once
/// now and then every day: the Core's, which knows where what comes back
/// after a reboot is kept (`restore`), with every tab that may come back.
pub fn sweep_daily(restore: Option<std::path::PathBuf>) {
    let _ = std::thread::Builder::new().name("chat-sweep".into()).spawn(move || {
        trust::settle();
        for hour in (0..24).cycle() {
            if hour == 0 {
                // Not while it cannot be told which tabs there are.
                if let Some(saved) = restore.as_deref().map_or_else(|| Some(Vec::new()), crate::restore::waits::all_said) {
                    journal::sweep(&saved);
                }
                crate::conversations::moved::sweep();
                left::sweep();
                visuals::sweep();
            }
            // Of keys, those a day old.
            if let Some(runtime) = secrets::runtime() {
                secrets::sweep(&runtime, std::time::SystemTime::now());
            }
            std::thread::sleep(Duration::from_secs(60 * 60));
        }
    });
}

/// The Core's word to the chat in Terminal `terminal`, where one is shown,
/// that it knows something else of the conversation there now.
pub fn stirs(terminal: u32) {
    host::around::stirs(terminal);
}

/// Whether the process `peer` of a socket speaks for a program, as this
/// computer's Core told `who` it is (`host::inside_as`). A peer that cannot
/// be told counts as inside.
pub fn inside_as(peer: Option<u32>, who: crate::who::Who) -> bool {
    host::inside_as(peer.map(|pid| pid as crate::sys::Pid), who)
}

/// Whether the process `peer` runs Moonship's own program, through which
/// alone a person's windows, phones and commands speak.
pub fn moonship_peer(peer: Option<u32>) -> bool {
    peer.is_some_and(|pid| host::moonship(pid as crate::sys::Pid))
}

/// The Terminal whose program holds chat `chat`, asked of every chat's
/// socket here.
pub fn holder(chat: &str) -> Option<String> {
    let folder = host::socket_path("0").parent()?.to_owned();
    for entry in std::fs::read_dir(folder).ok()?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(terminal) = name.strip_suffix(".sock") else { continue };
        let Ok(mut stream) = UnixStream::connect(entry.path()) else { continue };
        let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
        if stream.write_all(b"{\"hello\":1,\"app\":\"moonship\",\"last\":0}\n").is_err() {
            continue;
        }
        let mut first = String::new();
        if BufReader::new(stream).read_line(&mut first).is_ok() && J::parse(&first).is_some_and(|h| h.str("chat") == Some(chat)) {
            return Some(terminal.to_owned());
        }
    }
    None
}

/// A random id, for what has no id of its own.
pub(crate) fn journal_id() -> String {
    journal::new_id().unwrap_or_else(|_| format!("{:032x}", std::process::id()))
}

/// An id for a new conversation, as agents write theirs.
pub(crate) fn new_session() -> String {
    drive::claude::uuid_of(&journal_id())
}

/// The path the address of a file means, as in `file:///a%20b`; a plain one
/// is itself.
pub fn path_of(address: &str) -> String {
    let Some(mut rest) = address.strip_prefix("file://").map(str::as_bytes) else { return address.to_owned() };
    let mut bytes = Vec::with_capacity(rest.len());
    while let [first, after @ ..] = rest {
        let hex = after.get(..2).filter(|hex| *first == b'%' && hex.iter().all(u8::is_ascii_hexdigit));
        let byte = hex.and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        bytes.push(byte.unwrap_or(*first));
        rest = if byte.is_some() { &after[2..] } else { after };
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

pub fn run(args: &[&str]) -> Result<u8, String> {
    match args {
        ["--play", file] => program(Start::Play(file)).map(|()| 0),
        ["--open", chat] => program(Start::Open(chat, As::Before)).map(|()| 0),
        // The same program renewed after an update: it goes on with all the
        // person chose, the mode too.
        ["--open", chat, "--renew"] => program(Start::Open(chat, As::Renewed)).map(|()| 0),
        // One that went to another folder, with the agent's own program in
        // the Terminal, as it was.
        ["--open", chat, "--renew", "--terminal"] => program(Start::Open(chat, As::InTerminal)).map(|()| 0),
        // Or with its agent at once.
        ["--open", chat, "--renew", "--moved"] => program(Start::Open(chat, As::Moved)).map(|()| 0),
        // And once what its start waited for is there (0.50): what was
        // written meanwhile goes, or the agent begins as in a new chat.
        ["--open", chat, "--begun"] => program(Start::Open(chat, As::Begun)).map(|()| 0),
        // A start that waits for its folder.
        ["--begin", key] => program(Start::Begin(key)).map(|()| 0),
        ["--guard", group, chat] => drive::process::watch(group, chat).map(|()| 0),
        ["--agent", agent, rest @ ..] => {
            let mut new = New { agent, ..New::default() };
            let mut rest = rest.iter();
            while let Some(&flag) = rest.next() {
                let value = rest.next().map(|v| v.to_string()).ok_or_else(|| format!("{flag} takes a value"))?;
                match flag {
                    "--model" => new.model = Some(value),
                    "--effort" => new.effort = Some(value),
                    "--mode" => new.mode = Some(value),
                    "--resume" if session_id(agent, &value) => new.resume = Some(value),
                    "--from" if journal::valid(&value) => new.from.get_or_insert_default().0 = value,
                    "--at" if item_id(&value) => new.from.get_or_insert_default().1 = value,
                    "--as" if COPIES.contains(&value.as_str()) => new.from.get_or_insert_default().2 = Some(value),
                    "--after" => new.after = Some(value.parse().map_err(|_| "--after takes a process")?),
                    // The first words, as they are: also "-".
                    "--first" => new.message = Some(value),
                    // Words for the field of a copy, unsent (0.29).
                    "--draft" => new.draft = Some(value),
                    // A new workspace's setup, run first: of several
                    // repositories each one's, which begins with its command.
                    "--setup" | "--setup-root" | "--setup-path" | "--setup-name" => {
                        SetupPlan::take(&mut new.setups, flag, &value);
                    }
                    // What was made for it, over all that is said (0.50).
                    "--says" => new.says.extend(first::given(&value)),
                    _ => return Err(USAGE.into()),
                }
            }
            program(Start::New(Box::new(new))).map(|()| 0)
        }
        ["list"] => list().map(|()| 0),
        ["read", rest @ ..] => by_name::read(rest).map(|()| 0),
        ["send", rest @ ..] => sending::run(rest),
        // Words for the agent of a Terminal's conversation from a part of
        // Moonship, and what became of them (0.29).
        ["give", terminal, "--by", by, text] => give_from_cli(terminal, Some(by), text),
        ["give", terminal, text] => give_from_cli(terminal, None, text),
        ["stop", id] => simple(id, J::obj().with("do", "stop")),
        // What waits after a stop, or a failed turn, goes on (0.29).
        ["resume", id] => simple(id, J::obj().with("do", "go")),
        // Going on once its plan starts anew, or not.
        ["go-on", id] => simple(id, J::obj().with("do", "go-on").with("at", "reset")),
        ["go-on", id, "off"] => simple(id, J::obj().with("do", "go-on").with("at", "off")),
        ["form", id, form @ ("terminal" | "chat")] => {
            person()?;
            simple(id, J::obj().with("do", "form").with("form", *form))
        }
        ["continue", id] => continue_as_chat(id),
        ["rewind", id, message] => {
            person()?;
            simple(id, J::obj().with("do", "rewind").with("id", *message))
        }
        ["rewind", id, message, "--files"] => {
            person()?;
            simple(id, J::obj().with("do", "rewind").with("id", *message).with("files", true).with("all", true))
        }
        ["undo", id] => {
            person()?;
            simple(id, J::obj().with("do", "undo"))
        }
        // In the Terminal of an agent that needs another computer (0.52).
        ["carry", "--ask", to] => asks_to_go(to, ""),
        ["carry", "--ask", to, "--why", why] | ["carry", "--why", why, "--ask", to] => asks_to_go(to, why),
        ["turns", id] => turns(id).map(|()| 0),
        ["brief", id] => print_brief(id, false).map(|()| 0),
        // Of what was said in it since it began as a copy of another (0.52).
        ["brief", id, "--since"] => print_brief(id, true).map(|()| 0),
        ["export", id, rest @ ..] => export_to(id, rest).map(|()| 0),
        ["connect", id] => relay(id).map(|()| 0),
        ["follow", terminal] => follow(terminal).map(|()| 0),
        // Starts that program under nobody (`reach`).
        ["apart", terminal] => apart(terminal).map(|()| 0),
        // For an agent that goes to sleep, whose conversation is kept.
        ["whole", terminal, path] => whole(terminal, path).map(|()| 0),
        // A page for an answer, from the agent itself (0.51).
        ["show", rest @ ..] => visuals::taken::run(rest).map(|()| 0),
        // Beside the Core, which tells it of the agents at work.
        ["keep"] => kept::beside::run().map(|()| 0),
        // In an agent's own program, for a message typed to it there.
        ["keep", agent, session] => {
            if let Ok(folder) = std::env::current_dir() {
                kept::hold(agent, session, &folder);
            }
            Ok(0)
        }
        ["answer", id, ask, choice] => {
            person()?;
            answer(id, ask, choice)
        }
        _ => Err(USAGE.into()),
    }
}

enum Start<'a> {
    Play(&'a str),
    Open(&'a str, As),
    New(Box<New<'a>>),
    /// The start by its key, whose repository is cloned first, or whose
    /// files are on their way (`drive::coming`).
    Begin(&'a str),
}

/// How a conversation that is there is opened.
#[derive(Clone, Copy, PartialEq, Eq)]
enum As {
    /// As its program left it.
    Before,
    Renewed,
    /// Renewed, with the agent's own program in the Terminal then.
    InTerminal,
    /// Renewed in another folder, or back in the one before: its agent begins
    /// at once, so that whoever goes on there sees before the next message
    /// what it may do and which model answers, and can choose others.
    Moved,
    Begun,
}

#[derive(Default)]
struct New<'a> {
    agent: &'a str,
    model: Option<String>,
    effort: Option<String>,
    mode: Option<String>,
    resume: Option<String>,
    /// The process of the agent in the Terminal this chat takes over from:
    /// the agent starts here only once it is gone.
    after: Option<i32>,
    message: Option<String>,
    /// What runs before the agent's first process, one after the other.
    setups: Vec<SetupPlan>,
    /// The lines it begins with: what was made for it.
    says: Vec<J>,
    /// A chat of this computer it begins as a copy of, up to the end of the
    /// turn of an item of it; and whether that is a side question.
    /// The chat, the item, and how (`--as`).
    from: Option<Box<(String, String, Option<String>)>>,
    /// Words its field begins with, unsent: a copy's alone.
    draft: Option<String>,
}

/// This program anew, with the same words and `env`: it comes back only where
/// that could not be.
fn as_it_is_now(env: &[std::ffi::CString]) -> Result<(), String> {
    use std::os::unix::ffi::OsStrExt;
    let words = |word: &std::ffi::OsStr| std::ffi::CString::new(word.as_bytes()).map_err(|e| e.to_string());
    let program = words(std::env::current_exe().map_err(|e| e.to_string())?.as_os_str())?;
    let argv = std::env::args_os().map(|word| words(&word)).collect::<Result<Vec<_>, _>>()?;
    Err(format!("This chat could not begin with its agent ({}).", crate::sys::exec(&program, &argv, env)))
}

/// The start that waits by the `key` of a chat, if one does. It is asked for
/// again for a moment where that cannot be read: a program that ends takes its
/// tab with it, and a clone goes on for one that is there.
fn what_waits(key: Option<&str>) -> Result<Option<place::Waiting>, String> {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        match key.map_or(Ok(None), place::waiting) {
            Err(_) if Instant::now() < until => std::thread::sleep(Duration::from_millis(100)),
            told => return told,
        }
    }
}

/// Whether this version can go on with the chat of this head: asked before
/// anything of it is settled, so that one which cannot is left as it is.
fn goes_on(head: &J) -> Result<(), String> {
    match head.str("agent") {
        Some("claude" | "codex" | "pi") => Ok(()),
        _ if head.flag("play") => Ok(()),
        // What waits for its folder goes on before there is an agent, and in a
        // Terminal alone there will be none.
        Some(_) if what_waits(head.str("begin").filter(|key| !key.is_empty()))?.is_some() => Ok(()),
        Some("") => Err("That start is not there any more.".into()),
        Some(agent) if drive::acp::Acp::agent(agent).is_some() => Ok(()),
        Some(agent) => Err(format!("Moonship {} cannot go on with a chat with {agent}", version!())),
        None => Err("The first line of this conversation is damaged, so its agent is not known. Nothing in it was changed.".into()),
    }
}

/// The program of a chat's Terminal.
fn program(start: Start) -> Result<(), String> {
    drive::process::takes_over();
    let waits = match &start {
        Start::Begin(key) => Some(what_waits(Some(key))?.ok_or("That start is not there any more.")?),
        _ => None,
    };
    // Its conversation is there where its program began before.
    let start = match &waits {
        Some(waits) if journal::exists(&waits.chat) => Start::Open(&waits.chat, As::Before),
        _ => start,
    };
    // Where its agent keeps what was said there, and in which account it goes
    // on, is for the login shell to say: one that is slow, as while the computer
    // starts, is waited for before any of that is looked for. Where it does not
    // answer, the chat is there and its agent is not begun.
    if matches!(start, Start::Open(..) | Start::New(_)) && crate::agents::environment::answers().is_err() {
        eprintln!("moonship: {}", crate::agents::environment::SILENT);
    }
    let in_terminal = matches!(start, Start::Open(_, As::InTerminal));
    let mut folder = std::env::current_dir().map(|d| d.display().to_string()).unwrap_or_default();
    let mut first = None;
    // A new workspace's setup: kept in the head, run before the agent.
    let (setups, again) = match &start {
        Start::New(new) => (SetupPlan::named(new.setups.clone()), false),
        _ => (Vec::new(), true),
    };
    let says = if let Start::New(new) = &start { new.says.clone() } else { Vec::new() };
    let with_setup = |head: J| SetupPlan::keep(&setups, head);
    let (mut talk, driver): (talk::Talk, Box<dyn drive::Driver>) = match start {
        Start::Play(file) => {
            let (head, player) = play::load(file)?;
            let chat = journal::new_id()?;
            let agent = head.str("agent").unwrap_or("claude");
            let name = head.str("name").unwrap_or(match title(agent) {
                "Agent" => "Claude Code",
                title => title,
            });
            let head = J::obj()
                .with("chat", chat.as_str())
                .with("agent", agent)
                .with("name", name)
                .with("folder", head.str("folder").unwrap_or(&folder))
                .with("session", head.str("session").unwrap_or_default())
                .with("version", version!())
                .with("created", js::now_ms())
                .with("play", true);
            (talk::Talk::create(&chat, head)?, Box::new(player))
        }
        Start::Begin(_) => {
            let (talk, coming) = drive::coming::Coming::begin(waits.clone().ok_or("That start is not there any more.")?)?;
            (talk, Box::new(coming))
        }
        Start::Open(chat, opened) => {
            if !journal::valid(chat) {
                return Err(format!("{chat} is no chat: one is 32 hexadecimal digits"));
            }
            let head = journal::head_now(chat);
            head.as_ref().map_or(Ok(()), goes_on)?;
            // Its agent is another than the one its Terminal was made for.
            if let Some((folder, profile)) = head.as_ref().and_then(journal::had_through)
                && let Some(env) = host::environment_of(&profile, &folder)
            {
                as_it_is_now(&env)?;
            }
            // A turn the program lost is finished from Claude's own
            // transcript, where it has one (rule 8); else it ends unknown.
            // Codex's server tells it, but for what the chat has already.
            let mut known = Vec::new();
            let mut talk = talk::Talk::open_then(chat, |talk| {
                if talk.head.str("agent") == Some("codex") {
                    known = talk.known();
                }
                if talk.head.str("agent") != Some("claude") || talk.head.flag("play") {
                    return;
                }
                let Some((turn, key, known)) = talk.lost_turn() else { return };
                let place = talk.head.str("folder").unwrap_or_default().to_owned();
                let session = talk.head.str("session").unwrap_or_default().to_owned();
                let Some((items, end)) = drive::claude::lost_turn(&session, &key, &known, &place) else { return };
                let id = turn.str("id").unwrap_or_default().to_owned();
                let items = items.into_iter().map(|item| item.with("turn", id.as_str())).collect();
                talk.finish_lost(&turn, items, end);
            })?;
            talk.says_its_profile();
            // What it waits for goes on without anybody, and so does it.
            if let Some(waits) = what_waits(talk.begins())? {
                let (talk, coming) = drive::coming::Coming::again(waits, talk);
                return shown(talk, Box::new(coming), None, false);
            }
            if let Some(key) = talk.head.str("placed").filter(|key| !key.is_empty()) {
                place::begun_by_now(key);
            }
            // What was written while it waited goes now; without any of it,
            // and with no setup before it, the agent begins as in a new chat.
            // Nor through a profile that is away: that is said, and the chat is
            // there to be read.
            let away = talk.head.str("agent").and_then(agent_of).and_then(crate::profiles::away).is_some();
            let begins = !away && talk.head.get("setup").is_none() && (opened == As::Moved || opened == As::Begun && talk.known().is_empty());
            if opened == As::Begun {
                talk.waits_on();
            }
            let agent = talk.head.str("agent").map(str::to_owned);
            let chosen = |id: &str| talk.head.str(id).filter(|v| !v.is_empty()).map(str::to_owned);
            // Of another day it goes on in the mode of the person's own
            // settings, and in one chosen here where that lets it do less than
            // its profile.
            let narrower = |mode: &String| agent.as_deref().and_then(agent_of).is_some_and(|agent| crate::profiles::access::lets_less(agent, mode));
            let mode = chosen("mode").filter(|mode| opened != As::Before || narrower(mode));
            let driver: Box<dyn drive::Driver> = match agent.as_deref() {
                _ if talk.head.flag("play") => Box::new(play::load("/dev/null")?.1),
                Some("claude") => {
                    let place = talk.head.str("folder").unwrap_or(&folder).to_owned();
                    let session = talk.head.str("session").unwrap_or_default().to_owned();
                    // Opening never starts the agent: the next message does,
                    // with the model and effort chosen (rule 7).
                    // One that was taken up again without an effort works as
                    // hard as its profile says.
                    let effort = chosen("effort").or_else(|| crate::profiles::effort(crate::agents::Agent::Claude));
                    let mut claude = drive::claude::Claude::new(&talk.chat, &place, &session, chosen("model"), effort, mode);
                    claude.begun(talk.head.str("begun") == Some("yes"));
                    claude.as_chosen(&talk.head);
                    claude.forked(drive::back::Fork::of(talk.head.get("fork")));
                    claude.knows(&talk.head);
                    if begins {
                        said(claude.start());
                    } else {
                        claude.opened();
                    }
                    Box::new(claude)
                }
                Some("codex") => {
                    let place = talk.head.str("folder").unwrap_or(&folder).to_owned();
                    let session = talk.head.str("session").unwrap_or_default().to_owned();
                    let chosen = drive::codex::own::Chosen { model: chosen("model"), effort: chosen("effort"), mode, ..Default::default() };
                    let mut joined = drive::codex::joined::Joined::own(&talk.chat, &place, &session, chosen, &known);
                    joined.kept(talk.head.str("access").map(str::to_owned));
                    joined.forked(drive::back::Fork::of(talk.head.get("fork")), talk.head.get("from").and_then(|f| f.str("as")) == Some("side"));
                    joined.knows(&talk.head);
                    joined.placed(talk.head.str("placed") == Some("yes"));
                    // A turn may go on at the server, and Codex may ask:
                    // joined at once, unless a setup is to run first.
                    if !away && (!session.is_empty() || talk.head.get("setup").is_none()) {
                        joined.start();
                    }
                    Box::new(joined)
                }
                Some("pi") => {
                    let place = talk.head.str("folder").unwrap_or(&folder).to_owned();
                    let session = talk.head.str("session").unwrap_or_default().to_owned();
                    let mut pi = drive::pi::Pi::new(&talk.chat, &place, &session, chosen("model"), chosen("effort"));
                    pi.forked(&talk.head);
                    pi.knows(&talk.head);
                    if begins {
                        said(pi.start());
                    } else {
                        pi.opened();
                    }
                    Box::new(pi)
                }
                Some(agent) if drive::acp::Acp::agent(agent).is_some() => {
                    let place = talk.head.str("folder").unwrap_or(&folder).to_owned();
                    let session = talk.head.str("session").unwrap_or_default().to_owned();
                    let mut acp = drive::acp::Acp::new(agent, &talk.chat, &place, &session, chosen("model"), mode);
                    acp.effort(chosen("effort"));
                    acp.replays(talk.len() == 0 && opened != As::Begun);
                    acp.knows(&talk.head);
                    if begins {
                        said(acp.start());
                    } else {
                        acp.opens_again();
                    }
                    Box::new(acp)
                }
                _ => return Err(goes_on(&talk.head).err().unwrap_or_default()),
            };
            (talk, driver)
        }
        Start::New(mut new) if new.agent == "codex" => {
            let chat = journal::new_id()?;
            // A conversation of Codex's found again goes on here.
            let session = new.resume.clone().unwrap_or_default();
            let copy = copy_of(&mut new, &chat, &mut folder)?;
            let mut head = head_of(&chat, "codex", "Codex", &folder, &session);
            for (id, chosen) in [("model", &new.model), ("effort", &new.effort), ("mode", &new.mode)] {
                if let Some(chosen) = chosen {
                    head.set(id, chosen.as_str());
                }
            }
            if let Some(copy) = &copy {
                copy.mark(&mut head);
            }
            // One that went on in this folder is told so with each turn.
            let placed = crate::conversations::moved::goes_on_in("codex", &session, &folder);
            if placed {
                head.set("placed", "yes");
            }
            let mut talk = talk::Talk::create(&chat, with_setup(head))?;
            let chosen = drive::codex::own::Chosen { model: new.model.clone(), effort: new.effort.clone(), mode: new.mode.clone(), ..Default::default() };
            let mut joined = drive::codex::joined::Joined::own(&chat, &folder, &session, chosen, &[]);
            joined.placed(placed);
            if let Some(copy) = copy {
                joined.forked(copy.fork.clone(), copy.side());
                copy.into(&mut talk);
            }
            first = new.message.filter(|m| !m.trim().is_empty());
            // Begun empty, it finds the server at once, for what can be
            // chosen, and one found again for what was said; first words
            // and a setup come first.
            if (first.is_none() || !session.is_empty()) && setups.is_empty() {
                joined.start();
            }
            (talk, Box::new(joined))
        }
        Start::New(mut new) if new.agent == "pi" => {
            let chat = journal::new_id()?;
            // A conversation of Pi's found again, or one that ran in a
            // Terminal, goes on here; else one of its own, named now.
            let session = match &new.resume {
                Some(session) => session.clone(),
                None => drive::claude::uuid_of(&journal::new_id()?),
            };
            let copy = copy_of(&mut new, &chat, &mut folder)?;
            let mut head = head_of(&chat, "pi", "Pi", &folder, &session);
            for (id, chosen) in [("model", &new.model), ("effort", &new.effort)] {
                if let Some(chosen) = chosen {
                    head.set(id, chosen.as_str());
                }
            }
            if let Some(copy) = &copy {
                copy.mark(&mut head);
            }
            let mut talk = talk::Talk::create(&chat, with_setup(head))?;
            let mut pi = drive::pi::Pi::new(&chat, &folder, &session, new.model.clone(), new.effort.clone());
            pi.after(new.after);
            pi.forked(&talk.head);
            if let Some(copy) = copy {
                copy.into(&mut talk);
                // What came along was said in the conversation it is of, and
                // what is said from here on in its own: a copy of this one
                // looks for each where it was said.
                talk.apply(drive::Event::Head(J::obj().with("session", session.as_str())), &mut pi);
            }
            if new.resume.is_some() {
                // What was said so far, from Pi's own file of it.
                talk.import(drive::pi::said(&session, &folder));
            }
            first = new.message.filter(|m| !m.trim().is_empty());
            // One from a Terminal begins with the next message: what there is to
            // choose is told before.
            if first.is_none() && new.after.is_some() {
                pi.opened();
            }
            // A new chat asks Pi what it offers at once; no turn runs.
            if first.is_none()
                && setups.is_empty()
                && new.after.is_none()
                && let Err(why) = pi.start()
            {
                eprintln!("moonship: {why}");
            }
            (talk, Box::new(pi))
        }
        Start::New(mut new) if drive::acp::Acp::agent(new.agent).is_some() => {
            let chat = journal::new_id()?;
            let session = new.resume.clone().unwrap_or_default();
            let copy = copy_of(&mut new, &chat, &mut folder)?;
            let mut head = head_of(&chat, new.agent, drive::acp::Acp::name(new.agent), &folder, &session);
            for (id, chosen) in [("model", &new.model), ("effort", &new.effort), ("mode", &new.mode)] {
                if let Some(chosen) = chosen {
                    head.set(id, chosen.as_str());
                }
            }
            // The name its person gave it is in the journal of before alone.
            if let Some(name) = new.resume.as_deref().and_then(|session| journal::named(new.agent, session)) {
                head.set("title", name);
                head.set(journal::NAMED, true);
            }
            if let Some(copy) = &copy {
                copy.mark(&mut head);
            }
            let mut talk = talk::Talk::create(&chat, with_setup(head))?;
            if let Some(copy) = copy {
                copy.into(&mut talk);
            }
            let mut acp = drive::acp::Acp::new(new.agent, &chat, &folder, &session, new.model.clone(), new.mode.clone());
            acp.effort(new.effort.clone());
            // One found again tells what was said as it loads it.
            acp.replays(new.resume.is_some());
            first = new.message.filter(|m| !m.trim().is_empty());
            if first.is_none()
                && setups.is_empty()
                && let Err(why) = acp.start()
            {
                eprintln!("moonship: {why}");
            }
            (talk, Box::new(acp))
        }
        Start::New(mut new) => {
            if new.agent != "claude" {
                return Err(format!("a chat with {} is not here yet: claude is", new.agent));
            }
            // One that was left to the background goes on as what it is there.
            if let Some(onward) = new.resume.as_deref().and_then(|of| crate::claude::background::onward(claude_home().as_deref(), of)) {
                crate::claude::background::comes_back(&onward, false);
                new.resume = Some(onward);
            }
            // One that runs in a Terminal goes on as it was there. Any other
            // has its model from Claude Code, which forgets how hard it
            // worked: the profile says that, or else the conversation.
            if let (Some(session), None, None) = (&new.resume, new.after, &new.effort) {
                let had = || drive::claude::as_it_was(session)[1].take();
                new.effort = crate::profiles::effort(crate::agents::Agent::Claude).or_else(had);
            }
            if let (Some(session), Some(_)) = (&new.resume, new.after) {
                let was = drive::claude::as_it_was(session);
                for (kept, was) in [&mut new.model, &mut new.effort, &mut new.mode].into_iter().zip(was) {
                    *kept = kept.take().or(was);
                }
                new.effort = new.effort.take().or_else(|| crate::profiles::effort(crate::agents::Agent::Claude));
            }
            let chat = journal::new_id()?;
            // One that went on in this folder and has its record in another's
            // begins here as a copy of all of it.
            let whole = new.resume.as_deref().and_then(|of| crate::conversations::moved::copies(claude_home().as_deref(), of, &folder));
            let session = match (&whole, &new.resume) {
                (Some((_, session)), _) | (None, Some(session)) => session.clone(),
                (None, None) => drive::claude::uuid_of(&journal::new_id()?),
            };
            // A copy of another chat up to an answer: what was said there,
            // and Claude's own copy of its conversation up to that answer.
            let copy = copy_of(&mut new, &chat, &mut folder)?;
            let whole = whole.map(|(of, _)| drive::back::Fork::of_all(&of));
            let mut head = head_of(&chat, "claude", "Claude Code", &folder, &session);
            if let Some(fork) = &whole {
                head.set("fork", fork.json());
            }
            for (id, chosen) in [("model", &new.model), ("effort", &new.effort), ("mode", &new.mode)] {
                if let Some(chosen) = chosen {
                    head.set(id, chosen.as_str());
                }
            }
            if let Some(copy) = &copy {
                copy.mark(&mut head);
            }
            let mut talk = talk::Talk::create(&chat, with_setup(head))?;
            let mut claude = drive::claude::Claude::new(&chat, &folder, &session, new.model.clone(), new.effort.clone(), new.mode.clone());
            claude.as_chosen(&talk.head);
            claude.after(new.after);
            if let Some(copy) = copy {
                claude.forked(copy.fork.clone());
                copy.into(&mut talk);
            }
            let said = whole.as_ref().map(|fork| fork.from.clone()).or_else(|| new.resume.clone());
            if whole.is_some() {
                claude.forked(whole);
            }
            if let Some(said) = said {
                // A conversation begun in a Terminal: what was said there,
                // from Claude's own transcript. Its agent starts with the
                // next message, once the Terminal's is gone.
                talk.import(drive::claude::said_since(&said, None, &folder));
            }
            first = new.message.filter(|m| !m.trim().is_empty());
            // One that goes on begins with the next message: what there is to
            // choose is told before.
            if new.resume.is_some() && first.is_none() {
                claude.opened();
            }
            // A new chat asks Claude what it offers at once; no turn runs.
            // Its first words, if any, start it instead, once they are in
            // the journal.
            if new.resume.is_none()
                && first.is_none()
                && setups.is_empty()
                && let Err(why) = claude.start()
            {
                eprintln!("moonship: {why}");
            }
            (talk, Box::new(claude))
        }
    };
    for note in says {
        talk.put(note);
    }
    // The setup first, before the agent's first process; opened again in
    // the middle of it, it is not run again by itself.
    let driver = if again { drive::setup::Setup::again(driver, &talk) } else { drive::setup::Setup::before(driver, &talk.chat, setups) };
    shown(talk, driver, first, in_terminal)
}

/// The head of a new chat with `agent`, in `folder` and its conversation
/// `session`. It says the profile too: opened again once its tab is gone, the
/// chat goes on where it was, as its conversation is in the home of that one.
fn head_of(chat: &str, agent: &str, name: &str, folder: &str, session: &str) -> J {
    let head = J::obj().with("chat", chat).with("agent", agent).with("name", name).with("folder", folder).with("session", session).with("version", version!()).with("created", js::now_ms());
    let through = agent_of(agent).map(|agent| crate::profiles::told(agent).profile).unwrap_or_default();
    if through.is_empty() { head } else { head.with("through", through) }
}

/// Says where it is read why an agent did not begin.
fn said(began: Result<(), String>) {
    if let Err(why) = began {
        eprintln!("moonship: {why}");
    }
}

/// Where the program of a chat, which this is, is reached.
fn own_socket() -> std::path::PathBuf {
    let terminal = std::env::var("MOONSHIP_TERMINAL").ok().filter(|t| t.parse::<u32>().is_ok()).unwrap_or_else(|| format!("p{}", std::process::id()));
    host::socket_path(&terminal)
}

/// The conversation `talk` with its agent's `driver` in this Terminal, until
/// it is over; `first` is said to it at once, or its agent's own program has
/// the Terminal then.
fn shown(talk: talk::Talk, mut driver: Box<dyn drive::Driver>, first: Option<String>, in_terminal: bool) -> Result<(), String> {
    let path = own_socket();
    let listener = host::listen(&path, true)?;
    let interactive = crate::sys::window_size(0).is_ok();
    let raw = if interactive { crate::sys::RawMode::editor(0).ok() } else { None };
    let mut show = show::Show::new(talk.head.str("agent").unwrap_or_default(), interactive);
    let name = talk.head.str("name").unwrap_or_default().to_owned();
    let place = talk.head.str("folder").unwrap_or_default().to_owned();
    // A folder that is on its way is none to open it in again.
    let at = driver.begins().map_or_else(|| place.clone(), |coming| coming.at().to_owned());
    show.resume(&talk.chat, &at);
    show.header(&name, &place, &talk.chat);
    if talk.len() > 20 {
        show.items(vec![J::obj().with("id", "earlier").with("kind", "note").with("tone", "plain").with("text", format!("{} earlier items: moonship chat read", talk.len() - 20))]);
    }
    show.items(talk.recent(20));
    if !interactive {
        eprintln!("chat {} at {}", talk.chat, path.display());
    }
    let mut host = host::Host::new(talk, driver, show, listener, path, raw)?;
    host.left_behind();
    if let Some(text) = first {
        host.say(&text);
    }
    if in_terminal {
        let _ = host.go_to_terminal();
    }
    host.run()
}

/// `moonship hook claude-line`: held open by Moonship's mod in Claude Code.
pub fn claude_line() {
    drive::follow::line::run();
}

/// `moonship hook claude-asks`: run by the same mod's hook, where an MCP server
/// asks the person something.
pub fn claude_asks() {
    drive::follow::served::run();
}

/// `moonship hook unchecked MODE REASON`: asked by the same mod, whether a
/// deletion Claude Code cannot check is refused.
pub fn unchecked_deletion(args: &[&str]) {
    drive::claude::unchecked::hook(args);
}

/// `moonship chat follow TERMINAL`: the conversation that goes on in an
/// agent's own program in Terminal `terminal`, shown as a chat at the
/// Terminal's socket without stopping it, until half an hour after its last
/// client. Two started at once: the first serves both.
fn follow(terminal: &str) -> Result<(), String> {
    let terminal: u32 = terminal.parse().map_err(|_| USAGE)?;
    // A window's Chromium leaves its own open to every program on Linux.
    crate::sys::close_inherited(&[]).map_err(|e| e.to_string())?;
    let path = host::socket_path(&terminal.to_string());
    if UnixStream::connect(&path).is_ok() {
        return Ok(());
    }
    crate::apart::for_itself();
    let (watch, told) = drive::watch::Watch::open(terminal)?;
    let known = |agent: &str, name: &str| (agent.to_owned(), name.to_owned());
    let (mut agent, mut name) = match told.agent.as_str() {
        "claude" => known("claude", "Claude Code"),
        "codex" => known("codex", "Codex"),
        "antigravity" => known("antigravity", "Antigravity"),
        "pi" => known("pi", "Pi"),
        // Which agent it runs is in its record.
        crate::consult::HELPER => known(crate::consult::HELPER, ""),
        _ => return Err("This Moonship cannot show that agent's conversation.".into()),
    };
    let listener = match host::listen(&path, false) {
        Ok(listener) => listener,
        Err(_) if UnixStream::connect(&path).is_ok() => return Ok(()),
        Err(why) => return Err(why),
    };
    // What started it waits for this (`apart`).
    let _ = crate::sys::print_nowhere();
    let (pid, session) = (told.pid, told.session.clone());
    let mut chat = journal::there(terminal, pid);
    let (driver, folder): (Box<dyn drive::Driver>, String) = if agent == crate::consult::HELPER {
        let helper = drive::helper::Helper::open(watch, told).inspect_err(|why| tell(&listener, &path, why))?;
        (agent, name) = helper.agent();
        let folder = helper.folder().to_owned();
        (Box::new(helper), folder)
    } else if told.sleeps() {
        // Shown as it was kept, until a message wakes the agent.
        chat = Some(journal::asleep(terminal, &told.kind));
        (Box::new(drive::asleep::Asleep::of(watch, &told, &name, ways())), told.folder)
    } else {
        let (follower, folder) = follower(watch, told.clone(), drive::join::NEWEST).inspect_err(|why| tell(&listener, &path, why))?;
        (Box::new(drive::asleep::Asleep::around(follower, terminal, &told, &name, ways())), folder)
    };
    let chat = chat.map_or_else(journal::new_id, Ok)?;
    let head = J::obj()
        .with("chat", chat.as_str())
        .with("agent", agent.as_str())
        .with("name", name)
        .with("folder", folder)
        .with("session", session)
        .with("version", version!())
        .with("created", js::now_ms());
    let fleeting = path.with_file_name(format!("follow-{}.jsonl", std::process::id()));
    let talk = talk::Talk::fleeting(&chat, head, &fleeting)?;
    // Nothing is shown here: it has no Terminal of its own.
    let mut show = show::Show::new(&agent, false);
    show.pause(true);
    host::Host::new(talk, driver, show, listener, path, None)?.run()
}

/// `moonship chat apart TERMINAL`, for [`reach`]: starts the program that
/// follows the conversation there, and ends as soon as that one listens or
/// has ended. So it is nobody's from its first moment: whoever came first may
/// stay, as `moonship chat connect` does, and below one inside a Terminal the
/// Core takes it for a program there, which may not hold back what is typed
/// while a message goes in. The message would wait for as long as that one
/// stays, and so would the person's own.
fn apart(terminal: &str) -> Result<(), String> {
    use std::process::{Command, Stdio};
    let mut command = Command::new(crate::beside::own().map_err(|e| e.to_string())?);
    command.args(["chat", "follow", terminal]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).env_remove("MOONSHIP_TERMINAL");
    let mut child = crate::sys::detached(&mut command).map_err(|e| e.to_string())?;
    // Nothing is said there: it is let go of (`follow`).
    let _ = child.stdout.take().map(|mut listens| listens.read(&mut [0]));
    Ok(())
}

/// What follows the conversation of an agent that is awake, one of the four
/// the chat can show in its own program, as the Core `told` of it, once it
/// has read that, as much as it `reads` where a server has it; and the
/// folder the agent works in.
fn follower(watch: drive::watch::Watch, told: drive::watch::Told, reads: drive::join::Reads) -> Result<(Box<dyn drive::Driver>, String), String> {
    Ok(match told.agent.as_str() {
        "codex" => {
            let joined = drive::codex::joined::Joined::open(watch, told, reads)?;
            let folder = joined.folder().to_owned();
            (Box::new(joined), folder)
        }
        "antigravity" => {
            let joined = drive::antigravity::joined::Joined::open(watch, told, reads)?;
            let folder = joined.folder().to_owned();
            (Box::new(joined), folder)
        }
        "pi" => {
            let mut follow = drive::pi::follow::Follow::new(watch, told);
            follow.read();
            let folder = follow.folder().to_owned();
            (Box::new(follow), folder)
        }
        "claude" => {
            let mut follow = drive::follow::Follow::new(watch, told);
            follow.read();
            let folder = follow.folder().to_owned();
            (Box::new(follow), folder)
        }
        _ => return Err("This Moonship cannot show that agent's conversation.".into()),
    })
}

/// What the chat of an agent that may sleep asks of this Moonship.
fn ways() -> drive::asleep::Ways {
    let follows = |terminal| {
        let (watch, told) = drive::watch::Watch::open(terminal)?;
        if told.sleeps() { Err(drive::ELSEWHERE.to_owned()) } else { follower(watch, told, drive::join::NEWEST).map(|(follower, _)| follower) }
    };
    let wakes = |terminal| {
        let Ok(Some(mut core)) = crate::cli::local_connection(false) else { return false };
        let _ = core.set_read_timeout(Some(Duration::from_secs(2)));
        crate::asleep::wake(&mut core, &[terminal]);
        true
    };
    drive::asleep::Ways { follows: Box::new(follows), screen: Box::new(|terminal: u32| crate::screen_of(&terminal.to_string()).ok()), wakes: Box::new(wakes) }
}

/// Whether the program at `path` that follows a conversation is gone: it
/// ends as a client comes once its Terminal shows another, and an older
/// version gives way to this one once it is quiet (`quiet`): what it holds
/// alone, a message waiting its turn or a card open, would go with it
/// (0.31.1). That would serve for as long as a client stays, and an update
/// would bring nothing to a conversation that is open: a window asks again
/// once it is quiet (`Talk::renew`). A newer one is left alone, so that two
/// versions on a computer never take turns; a chat's own program takes up
/// the update by itself.
fn gave_way(path: &std::path::Path) -> bool {
    let older = || {
        let mut stream = UnixStream::connect(path).ok()?;
        stream.set_read_timeout(Some(Duration::from_millis(500))).ok()?;
        stream.write_all(b"{\"hello\":1,\"app\":\"update\",\"last\":0}\n").ok()?;
        let mut lines = BufReader::new(stream.try_clone().ok()?).lines().map_while(Result::ok).filter_map(|line| J::parse(&line));
        let version = crate::update::Version::parse(lines.next()?.str("version")?)?;
        if version >= crate::update::Version::current() {
            return None;
        }
        let (mut state, mut items) = (None, Vec::new());
        for line in lines.take_while(|line| line.get("ready").is_none()) {
            items.extend(line.arr("set").iter().cloned());
            if let Some(told) = line.get("state") {
                state = Some(told.clone());
            }
        }
        let state = state?;
        (state.flag("follows") && quiet(&state, &items)).then_some(stream)
    };
    let Some(mut stream) = older() else { return !path.exists() };
    let _ = stream.write_all(b"{\"do\":\"yield\"}\n");
    let until = Instant::now() + Duration::from_secs(2);
    while path.exists() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    !path.exists()
}

/// Whether a chat holds nothing of its own beside its agent's record, as its
/// last `state` and its `items` tell: no turn runs, no card is open, no
/// message waits its turn or is on its way, and its Terminal is not asked
/// for another conversation. A follower's record comes back whole from the
/// agent's own; these would not (0.31.1).
pub fn quiet<'a>(state: &J, items: impl IntoIterator<Item = &'a J>) -> bool {
    let held = |name: &str| !state.arr(name).is_empty();
    let busy = items.into_iter().any(|item| match item.str("kind") {
        Some("user") => matches!(item.str("state"), Some("waiting" | "sending")),
        Some("ask") => item.str("state") == Some("open"),
        Some("turn") => item.get("end").is_none(),
        _ => false,
    });
    !busy && !held("asks") && !held("queue") && state.get("going").is_none() && !matches!(state.str("phase"), Some("working" | "asking"))
}

/// Tells whoever came to `listener`, at `path`, for a chat `why` there is
/// none: the one that started this does within a moment. The next starts
/// another.
fn tell(listener: &std::os::unix::net::UnixListener, path: &std::path::Path, why: &str) {
    let line = J::obj().with("error", why).text() + "\n";
    let until = Instant::now() + Duration::from_secs(1);
    let _ = listener.set_nonblocking(true);
    let mut told = false;
    while Instant::now() < until {
        match listener.accept() {
            Ok((mut client, _)) => told |= client.write_all(line.as_bytes()).is_ok(),
            Err(_) if told && !path.exists() => break,
            Err(_) if told => drop(std::fs::remove_file(path)),
            Err(_) => std::thread::sleep(Duration::from_millis(10)),
        }
    }
    let _ = std::fs::remove_file(path);
}

/// Whether something is typed, or put aside, in the prompt of `agent` that
/// Terminal `terminal` shows, and not sent. One that is only guessed is
/// looked at as the two that draw a prompt like no other's. Of an agent
/// whose screen Moonship does not read, nothing is known.
pub fn unsent_there(terminal: u32, agent: Option<crate::agents::Agent>) -> bool {
    use crate::agents::Agent;
    use drive::{codex, pi, prompt};
    let Ok(screen) = crate::screen_of(&terminal.to_string()) else { return false };
    let claude = || prompt::prompt(&screen).is_some_and(|prompt| prompt.stashed || !prompt.draft.is_empty());
    match agent {
        Some(Agent::Claude) => claude(),
        Some(Agent::Codex) => codex::joined::unsent(&screen),
        Some(Agent::Pi) => pi::follow::unsent(&screen),
        Some(_) => false,
        None => claude() || codex::joined::unsent(&screen),
    }
}

/// What the screen of an agent's own program tells of it.
#[derive(Default)]
pub struct There {
    /// Whether words stand in its field unsent; none where nobody can tell.
    pub typed: Option<bool>,
    /// An answer runs.
    pub busy: bool,
    pub works: Works,
}

/// Whether the field of `agent` is on its `screen`, and not something it asks
/// in its place.
pub fn field_stands(screen: &vt::Screen, agent: crate::agents::Agent) -> bool {
    drive::fields::stands(screen, agent)
}

/// The row of the answer chosen by now in a list that `agent` asks the person
/// to choose from on its `screen`.
pub fn list_stands(screen: &vt::Screen, agent: Option<crate::agents::Agent>) -> Option<usize> {
    drive::fields::chosen(screen, agent)
}

/// The first row of the field that `agent` left on its `screen`.
pub fn field_begins(screen: &vt::Screen, agent: crate::agents::Agent) -> Option<usize> {
    drive::fields::begins(screen, agent)
}

/// The words that stand unsent in the field of `agent` on its `screen`.
pub fn field_words(screen: &vt::Screen, agent: crate::agents::Agent) -> String {
    drive::fields::words(screen, agent)
}

/// How hard Claude Code thinks now, where its `screen` says it.
pub fn effort(screen: &vt::Screen) -> Option<String> {
    drive::prompt::effort(screen)
}

/// The same of `agent`, whose `screen` this is.
pub fn field_there(screen: &vt::Screen, agent: crate::agents::Agent) -> There {
    use drive::fields;
    There { typed: fields::typed(screen, agent), busy: fields::busy(screen, agent), works: fields::works(screen, agent) }
}

/// The record of `session` of the Claude Code in process `pid`: there from
/// its first message on.
pub fn record_there(pid: i32, session: &str) -> Option<std::path::PathBuf> {
    drive::claude::kept_in(&crate::claude::home_of(pid)?, session)
}

/// What the end of that record tells of a Claude Code at rest, which began in
/// microsecond `began` since 1970: the effort it works with, and whether a
/// loop of its own is to go on.
pub fn at_rest(record: &std::path::Path, began: u64) -> (Option<String>, bool) {
    drive::claude::at_rest(record, began as f64 / 1000.0)
}

/// Whether a task for a set time is still to come there, as that record tells.
pub fn has_tasks(record: &std::path::Path) -> bool {
    drive::claude::has_tasks(record)
}

/// Whether a person took back since then a rule or a folder that a Claude Code
/// was started with, as that record and those beside it tell.
pub fn took_back(record: &std::path::Path, began: u64) -> bool {
    drive::claude::took_back(record, began as f64 / 1000.0)
}

/// How long the conversation of an agent that goes to sleep may take to be
/// kept.
const KEEPS: Duration = Duration::from_secs(10);

/// Keeps the whole conversation of the agent in Terminal `terminal` in a
/// file at `path`, for its chat to show while it sleeps and after it woke:
/// 64 MiB at most, the oldest left out with a line that says so, and within
/// ten seconds. An error is why not; it goes to sleep all the same. Read by
/// a program of its own, `moonship chat whole`: a long one takes memory that
/// whoever asks here is not to hold.
pub fn keep_whole(terminal: u32, path: &std::path::Path) -> Result<(), String> {
    use std::process::{Command, Stdio};
    let mut command = Command::new(crate::beside::own().map_err(|e| e.to_string())?);
    command.args(["chat", "whole", &terminal.to_string()]).arg(path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    let mut child = crate::sys::detached(as_a_part(&mut command)).map_err(|e| e.to_string())?;
    let until = Instant::now() + KEEPS;
    let ended = loop {
        match child.try_wait() {
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(10)),
            Ok(ended) => break ended,
            Err(e) => return Err(e.to_string()),
        }
    };
    let Some(ended) = ended else {
        let _ = child.kill();
        let _ = child.wait();
        unsent::none_beside(path, child.id());
        return Err(format!("It took longer than {} seconds.", KEEPS.as_secs()));
    };
    let mut said = String::new();
    let _ = child.stderr.take().map(|mut said_to| said_to.read_to_string(&mut said));
    if ended.success() { Ok(()) } else { Err(said.trim().to_owned()) }
}

/// `moonship chat whole TERMINAL PATH`, for [`keep_whole`] alone.
fn whole(terminal: &str, path: &str) -> Result<(), String> {
    let (watch, told) = drive::watch::Watch::open(terminal.parse().map_err(|_| USAGE)?)?;
    let (mut follower, _) = follower(watch, told, drive::join::WHOLE)?;
    drive::asleep::whole::keep(std::path::Path::new(path), follower.events())
}

/// The chat of Terminal `terminal` where one runs now: none is started
/// for it.
pub fn reach_running(terminal: u32) -> Option<UnixStream> {
    let path = host::socket_path(&terminal.to_string());
    UnixStream::connect(&path).ok().filter(|_| !gave_way(&path))
}

/// Whether the chat at the other end of `stream` tells what it is.
fn tells(stream: UnixStream) -> bool {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    hello(stream, 0).is_ok()
}

/// A connection to the chat of Terminal `terminal` on this computer: its
/// own program's, else one that follows the Claude Code conversation that
/// goes on there, started for it, in 3 seconds at most.
pub fn reach(terminal: u32) -> Result<UnixStream, String> {
    use std::process::{Command, Stdio};
    let path = host::socket_path(&terminal.to_string());
    if let Ok(stream) = UnixStream::connect(&path)
        && !gave_way(&path)
    {
        return Ok(stream);
    }
    let none = || format!("Terminal {terminal} holds no chat.");
    let exe = crate::beside::own().map_err(|_| none())?;
    let terminal_id = terminal.to_string();
    let words = ["chat", "apart", &terminal_id];
    // Apart from the window that asks: a message may wait there for longer.
    let mut child = None;
    if !crate::apart::begin_here(exe, &words) {
        let mut command = Command::new(exe);
        command.args(words).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).env_remove("MOONSHIP_TERMINAL");
        child = Some(crate::sys::detached(&mut command).map_err(|_| none())?);
    }
    let until = Instant::now() + Duration::from_secs(3);
    let reached = loop {
        if let Ok(stream) = UnixStream::connect(&path) {
            break Ok(stream);
        }
        // It ended: what it started listens, there is no conversation to
        // follow, or another serves it.
        if child.as_mut().is_none_or(|child| matches!(child.try_wait(), Ok(Some(_)))) {
            break UnixStream::connect(&path).map_err(|_| none());
        }
        if Instant::now() >= until {
            break Err(none());
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let reached = reached.or_else(|none| its_own(terminal, &path).ok_or(none));
    // It is collected once it ends, here or with this process.
    if let Some(mut child) = child {
        let _ = std::thread::Builder::new().name("chat-follow".into()).spawn(move || child.wait());
    }
    reached
}

/// What the Core says of a Terminal that a follower asks about, where that is
/// a chat itself, and where a chat begins in it that did not say yet which.
pub const HOLDS: &str = "This Terminal holds a chat.";
pub const BEGINS: &str = "A chat begins in this Terminal.";

/// The chat that is Terminal `terminal`'s own program. It listens once it has
/// begun and read what it holds, which takes seconds on a computer that is
/// only starting, and nobody follows it: whoever comes in that time would be
/// told that there is no chat.
fn its_own(terminal: u32, path: &std::path::Path) -> Option<UnixStream> {
    let until = Instant::now() + Duration::from_secs(30);
    while Instant::now() < until && drive::watch::has_its_own(terminal) {
        for _ in 0..20 {
            if let Ok(stream) = UnixStream::connect(path) {
                return Some(stream);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    None
}

/// Whether `argv` is how a chat opens again: `moonship chat --open CHAT`,
/// and if so, which.
pub fn opened_by(argv: &[String]) -> Option<&str> {
    match argv {
        [exe, chat, open, id] if chat == "chat" && open == "--open" && journal::valid(id) => {
            (std::path::Path::new(exe).file_name()? == "moonship").then_some(id.as_str())
        }
        _ => None,
    }
}

/// Over a Bridge, the host's end of a `Chat` stream: the chat's own socket,
/// its bytes passed through both ways. A Terminal with no chat is told so
/// in a line, and the stream ends.
pub fn bridge(mut channel: UnixStream, terminal: u32, inside: bool) {
    let _ = std::thread::Builder::new().name("chat-bridge".into()).spawn(move || {
        let chat = match reach(terminal) {
            Ok(chat) => chat,
            Err(_) => {
                let line = J::obj().with("error", format!("Terminal {terminal} holds no chat.")).text();
                let _ = channel.write_all(format!("{line}\n").as_bytes());
                return;
            }
        };
        let (Ok(mut to_chat), Ok(mut from_channel)) = (chat.try_clone(), channel.try_clone()) else { return };
        // The first hop found the caller inside a Terminal: the chat hears
        // so before anything the caller says.
        if inside && to_chat.write_all(b"{\"inside\":true}\n").is_err() {
            return;
        }
        let upload = std::thread::spawn(move || {
            let _ = std::io::copy(&mut from_channel, &mut to_chat);
            let _ = to_chat.shutdown(std::net::Shutdown::Both);
            let _ = from_channel.shutdown(std::net::Shutdown::Both);
        });
        let (mut chat, mut channel) = (chat, channel);
        let _ = std::io::copy(&mut chat, &mut channel);
        let _ = chat.shutdown(std::net::Shutdown::Both);
        let _ = channel.shutdown(std::net::Shutdown::Both);
        let _ = upload.join();
    });
}

/// What tells a process that it runs in a Terminal, or below an agent of
/// a chat: both say so in what every process they start inherits.
const IN_TERMINAL: [&str; 3] = ["MOONSHIP_TERMINAL", drive::process::MARK, crate::codex::THREAD];

/// Whether this command runs in a Terminal, or below an agent of a chat.
fn in_terminal() -> bool {
    IN_TERMINAL.into_iter().any(|name| std::env::var_os(name).is_some())
}

/// `command` as a part of Moonship starts it, which gives words by itself
/// under its own name (`moonship chat give TERMINAL --by NAME`): with
/// nothing that would tell it it runs in a Terminal.
pub(crate) fn as_a_part(command: &mut std::process::Command) -> &mut std::process::Command {
    for name in IN_TERMINAL {
        command.env_remove(name);
    }
    command
}

/// Answers, a change of form: a person's, never a program's in a Terminal.
fn person() -> Result<(), String> {
    if in_terminal() { Err("Moonship cannot tell a person from a program inside a Terminal, so nothing there can answer this. Answer in a window or on a phone.".into()) } else { Ok(()) }
}

/// `moonship chat connect ID`: the chat's lines on standard input and output,
/// for a script that speaks them itself, as `nc -U` would, here or over a
/// Bridge. In a Terminal it tells the chat so first.
fn relay(id: &str) -> Result<(), String> {
    let mut stream = stream(id)?;
    if in_terminal() {
        stream.write_all(b"{\"inside\":true}\n").map_err(|e| e.to_string())?;
    }
    let (mut from, mut to) = (stream.try_clone().map_err(|e| e.to_string())?, stream);
    let up = std::thread::spawn(move || {
        pump(&mut std::io::stdin().lock(), &mut to);
        let _ = to.shutdown(std::net::Shutdown::Write);
    });
    pump(&mut from, &mut std::io::stdout().lock());
    drop(up);
    Ok(())
}

/// Bytes from one to the other as they come. Not `io::copy`, which on
/// Linux splices and so holds what came until more does.
fn pump(from: &mut impl Read, to: &mut impl Write) {
    let mut buffer = [0u8; 16384];
    while let Ok(n) = from.read(&mut buffer) {
        if n == 0 || to.write_all(&buffer[..n]).and_then(|()| to.flush()).is_err() {
            break;
        }
    }
}

/// A client's connection to a chat, past its first part.
struct Line {
    reader: BufReader<UnixStream>,
    writer: UnixStream,
    hello: J,
    items: Vec<J>,
    state: J,
}

/// Connects to the chat in Terminal `id`, or to chat `id` of this
/// computer, and reads its first part with the last `last` items.
fn connect(id: &str, last: usize) -> Result<Line, String> {
    greets(|| stream(id), last)
}

/// Connects to chat `chat` of this computer from the program of another, which
/// is not asked whether it is that one: it may be about to end, and answers
/// nobody then.
fn connect_beside(chat: &str) -> Result<Line, String> {
    let (path, _) = running(Some(own_socket())).find(|(_, hello)| hello.str("chat") == Some(chat)).ok_or_else(|| format!("chat {chat} is not open here"))?;
    greets(|| UnixStream::connect(&path).map_err(|e| e.to_string()), 0)
}

/// Connects to chat `chat` of this computer, which may be a conversation
/// that goes on in a Terminal: read there anew where the program that read
/// it ended meanwhile.
fn read_in(chat: &str) -> Result<Line, String> {
    if let Ok(line) = connect(chat, 0) {
        return Ok(line);
    }
    let gone = || format!("chat {chat} is not open here");
    let line = hello(reach(journal::terminal_of(chat).ok_or_else(gone)?)?, 0)?;
    if line.hello.str("chat") == Some(chat) { Ok(line) } else { Err(gone()) }
}

/// The stream to the chat in Terminal `id`, to chat `id` of this computer, or
/// to that of the conversation it names (`by_name`).
fn stream(id: &str) -> Result<UnixStream, String> {
    let id = &*by_name::terminal(id)?;
    let stream = match crate::bridge::selected() {
        Some(host) => {
            let terminal: u32 = id.parse().map_err(|_| "over a Bridge, name a chat by its Terminal")?;
            let mut stream = host.stream().map_err(|e| e.to_string())?;
            crate::wire::send(&mut stream, &crate::wire::Request::Chat { id: terminal, inside: in_terminal() }.encode()).map_err(|e| e.to_string())?;
            stream
        }
        None => {
            let path = if journal::valid(id) {
                running(None).find(|(_, hello)| hello.str("chat") == Some(id)).map(|(path, _)| path).ok_or_else(|| format!("chat {id} is not open here"))?
            } else if let Ok(terminal) = id.parse::<u32>() {
                return reach(terminal).map_err(|_| format!("there is no chat in {id}"));
            } else {
                return Err(format!("{id} is neither a Terminal nor a chat"));
            };
            UnixStream::connect(&path).map_err(|_| format!("there is no chat in {id}"))?
        }
    };
    Ok(stream)
}

/// Greets a chat on a line of `opens`. One that gives way to its next version,
/// or that only begins, may let a line go before it has told what it is. Nothing
/// was asked of it by then, so it is greeted again: what is told of all chats
/// left it out, and what was sent to it was said to have failed.
fn greets(opens: impl Fn() -> Result<UnixStream, String>, last: usize) -> Result<Line, String> {
    let mut tries = 0;
    loop {
        let began = Instant::now();
        match hello(opens()?, last) {
            Err(_) if tries < 3 && began.elapsed() < Duration::from_secs(1) => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(100));
            }
            told => return told,
        }
    }
}

fn hello(stream: UnixStream, last: usize) -> Result<Line, String> {
    let by = match crate::cli::terminal() {
        Some(terminal) => format!("Terminal {terminal}"),
        None => crate::sys::host_name().unwrap_or_else(|| "this computer".into()),
    };
    hello_as(stream, last, &by, in_terminal())
}

/// The first part, read as `by`: who the chat says wrote what is sent,
/// where it is a program's (`inside`), not the person's.
fn hello_as(stream: UnixStream, last: usize, by: &str, inside: bool) -> Result<Line, String> {
    stream.set_read_timeout(Some(Duration::from_secs(10))).map_err(|e| e.to_string())?;
    let mut writer = stream.try_clone().map_err(|e| e.to_string())?;
    let hello = J::obj().with("hello", 1u64).with("app", format!("cli {}", version!())).with("by", by).with("last", last);
    // In a Terminal it says so first: then it may read, send and stop only.
    if inside {
        writer.write_all(b"{\"inside\":true}\n").map_err(|e| e.to_string())?;
    }
    writer.write_all(format!("{}\n", hello.text()).as_bytes()).map_err(|e| e.to_string())?;
    let mut line = Line { reader: BufReader::new(stream), writer, hello: J::Null, items: Vec::new(), state: J::Null };
    loop {
        let value = line.next()?;
        if let Some(error) = value.str("error") {
            return Err(error.to_owned());
        }
        if value.get("hello").is_some() {
            line.hello = value;
        } else if value.flag("ready") {
            return Ok(line);
        } else {
            line.items.extend(value.arr("set").iter().cloned());
            if let Some(state) = value.get("state") {
                line.state = state.clone();
            }
        }
    }
}

impl Line {
    fn next(&mut self) -> Result<J, String> {
        let mut text = String::new();
        match self.reader.read_line(&mut text) {
            Ok(0) => Err("the chat ended the connection".into()),
            Ok(_) => J::parse(text.trim_end()).ok_or_else(|| "the chat said something unreadable".into()),
            Err(e) => Err(format!("the chat did not answer ({e})")),
        }
    }

    /// Asks, and waits for the answer to this very request.
    fn ask(&mut self, request: J) -> Result<J, String> {
        self.ask_for(request, Duration::from_secs(30))
    }

    /// The same for what takes longer than a look, as a file made of all of a
    /// conversation: nothing may come of it for as long as `patience`.
    fn ask_long(&mut self, request: J, patience: Duration) -> Result<J, String> {
        self.writer.set_read_timeout(Some(patience)).map_err(|e| e.to_string())?;
        self.ask_for(request, patience)
    }

    fn ask_for(&mut self, mut request: J, patience: Duration) -> Result<J, String> {
        let key = journal::new_id()?;
        request.set("key", key.as_str());
        self.writer.write_all(format!("{}\n", request.text()).as_bytes()).map_err(|e| e.to_string())?;
        let deadline = Instant::now() + patience;
        while Instant::now() < deadline {
            let value = self.next()?;
            if value.str("re") == Some(&key) {
                return match value.str("error") {
                    Some(error) => Err(error.to_owned()),
                    None => Ok(value),
                };
            }
        }
        Err("the chat did not answer".into())
    }
}

/// The chats of this computer that run now: their socket and first line.
fn chats() -> Vec<(std::path::PathBuf, J)> {
    let mut found: Vec<_> = running(None).collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

/// The same, each as it is asked, and without the one at `own`.
fn running(own: Option<std::path::PathBuf>) -> impl Iterator<Item = (std::path::PathBuf, J)> {
    let folder = crate::runtime::Runtime::locate().dir.join("chat");
    let paths = std::fs::read_dir(&folder).into_iter().flatten().flatten().map(|entry| entry.path());
    paths.filter(move |path| path.extension().is_some_and(|e| e == "sock") && Some(path) != own.as_ref()).filter_map(|path| {
        let line = greets(|| UnixStream::connect(&path).map_err(|e| e.to_string()), 0).ok()?;
        let phase = line.state.str("phase").unwrap_or_default().to_owned();
        Some((path, line.hello.with("phase", phase)))
    })
}

fn list() -> Result<(), String> {
    for (path, hello) in chats() {
        let terminal = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        println!(
            "{terminal}\t{}\t{}\t{}\t{}",
            hello.str("chat").unwrap_or_default(),
            hello.str("agent").unwrap_or_default(),
            hello.str("phase").unwrap_or_default(),
            hello.str("folder").unwrap_or_default()
        );
    }
    Ok(())
}

/// Each turn of the conversation, a line each: its item, how many files it
/// changed, lines added and removed, and the checkpoints of its files
/// before and after it (0.29). Where its project has several repositories
/// each has a line, which ends with its name.
fn turns(id: &str) -> Result<(), String> {
    let (_, items) = everything(id)?;
    let mut out = std::io::stdout().lock();
    for (n, turn) in items.iter().filter(|i| i.str("kind") == Some("turn")).enumerate() {
        let none = J::obj();
        let checkpoint = turn.get(talk::CHECKPOINT).unwrap_or(&none);
        for (counts, told) in std::iter::once((turn, checkpoint)).chain(checkpoint.arr("others").iter().map(|other| (other, other))) {
            let number = |key: &str| counts.num(key).filter(|n| n.is_finite() && *n >= 0.0).map_or_else(|| "-".to_owned(), |n| format!("{}", n as u64));
            let tree = |key: &str| told.str(key).unwrap_or("-");
            let name = told.str("name").map(|name| format!("\t{name}")).unwrap_or_default();
            let _ = writeln!(out, "{}\t{}\t{}\t+{}\t-{}\t{}\t{}{name}", n + 1, turn.str("id").unwrap_or_default(), number("files"), number("add"), number("del"), tree("before"), tree("after"));
        }
    }
    Ok(())
}

/// Whether a chat of before answered so: what is asked is not there yet.
fn unknown(why: &str) -> bool {
    why.contains("does not know")
}

/// How long a chat may take to make something of all of its conversation.
const MAKES: Duration = Duration::from_secs(120);

/// What another agent continuing the conversation would be told of it, or,
/// where it began as a copy of another, that one of what was said `since`.
fn print_brief(id: &str, since: bool) -> Result<(), String> {
    match connect(id, 0)?.ask_long(J::obj().with("do", "brief").with("since", since), MAKES) {
        Ok(told) => print!("{}", told.str("text").unwrap_or_default()),
        // One of before: made here of what it told.
        Err(why) if unknown(&why) && !since => {
            let (line, items) = everything(id)?;
            let hello = &line.hello;
            let said = |key: &str| hello.str(key).unwrap_or_default();
            print!("{}", brief::brief(&brief::Of { name: hello.str("name").unwrap_or("the agent"), folder: said("folder"), agent: said("agent"), session: "" }, &items));
        }
        Err(why) => return Err(why),
    }
    Ok(())
}

/// `moonship chat export ID [--as page|markdown] [--thoughts] [FILE|-]`: the
/// conversation as one file (0.52), wherever it is held, written here. With no
/// FILE it goes into this folder under the conversation's name, and never over
/// another; `-` is standard output.
fn export_to(id: &str, rest: &[&str]) -> Result<(), String> {
    let (mut of, mut thoughts, mut file) = (None, false, None);
    let mut rest = rest.iter();
    while let Some(word) = rest.next() {
        match *word {
            "--as" => of = Some(rest.next().and_then(|word| export::As::named(word)).ok_or("--as is page or markdown.")?),
            "--thoughts" => thoughts = true,
            word if file.is_none() && (word == "-" || !word.starts_with("--")) => file = Some(word),
            _ => return Err(USAGE.into()),
        }
    }
    let of = of.or_else(|| export::As::of_file(file?)).unwrap_or(export::As::Page);
    let mut line = connect(id, 0)?;
    let ask = |from: usize, stamp: Option<&str>| {
        let ask = J::obj().with("do", "export").with("as", of.word()).with("from", from).with("thoughts", thoughts);
        stamp.map_or(ask.clone(), |stamp| ask.with("stamp", stamp))
    };
    let first = line.ask_long(ask(0, None), MAKES).map_err(|why| if unknown(&why) { "This chat was begun by an earlier Moonship. It exports once it goes on with this one.".to_owned() } else { why })?;
    let (all, stamp) = (first.num("bytes").unwrap_or(0.0) as usize, first.str("stamp").map(str::to_owned));
    let data = |part: &J| part.str("data").and_then(|data| crate::resume::base64(data.as_bytes())).ok_or("The chat said something unreadable.");
    let mut bytes = data(&first)?;
    while bytes.len() < all {
        let part = data(&line.ask(ask(bytes.len(), stamp.as_deref()))?)?;
        if part.is_empty() {
            return Err("The chat did not tell all of it. Export it again.".into());
        }
        bytes.extend(part);
    }
    if file == Some("-") {
        return std::io::stdout().lock().write_all(&bytes).map_err(|e| e.to_string());
    }
    let written = match file {
        Some(file) => {
            std::fs::write(file, &bytes).map_err(|e| format!("{file} could not be written ({e})."))?;
            file.to_owned()
        }
        None => export::place(std::path::Path::new(""), first.str("name").unwrap_or("Conversation"), &bytes)?.display().to_string(),
    };
    println!("{written}");
    Ok(())
}

/// The chat as it was read, with its hello and state, and all its items,
/// in order.
fn everything(id: &str) -> Result<(Line, Vec<J>), String> {
    let mut line = connect(id, talk::PAGE_MAX)?;
    let mut items = std::mem::take(&mut line.items);
    let mut more = items.len() >= talk::PAGE_MAX;
    while more {
        let Some(first) = items.first().and_then(|i| i.str("id")).map(str::to_owned) else { break };
        let page = line.ask(J::obj().with("do", "page").with("before", first).with("count", talk::PAGE_MAX))?;
        more = page.flag("more");
        let mut older = page.arr("items").to_vec();
        if older.is_empty() {
            break;
        }
        older.append(&mut items);
        items = older;
    }
    items.sort_by(|a, b| a.num("at").unwrap_or(0.0).total_cmp(&b.num("at").unwrap_or(0.0)));
    Ok((line, items))
}

/// A conversation of this computer as what looks at it from outside reads it:
/// a chat, or one that goes on in its agent's own program in a Terminal.
pub(crate) struct Reading {
    line: Line,
    pub items: Vec<J>,
}

impl Reading {
    pub fn at(terminal: u32) -> Result<Reading, String> {
        let (line, items) = everything(&terminal.to_string())?;
        Ok(Reading { line, items })
    }

    /// What its program says of itself as one comes.
    pub fn hello(&self) -> &J {
        &self.line.hello
    }

    pub fn state(&self) -> &J {
        &self.line.state
    }

    /// Asks it by `key`, and waits until `until` for the answer: that it does
    /// what was asked, or why not. None where no answer came, so that it may
    /// do it all the same.
    pub fn ask(&mut self, request: J, key: &str, until: Instant) -> Option<Result<J, String>> {
        self.line.writer.write_all(format!("{}\n", request.with("key", key).text()).as_bytes()).ok()?;
        while let Some(left) = until.checked_duration_since(Instant::now()).filter(|left| !left.is_zero()) {
            self.line.reader.get_ref().set_read_timeout(Some(left)).ok()?;
            let told = self.line.next().ok()?;
            if told.str("re") == Some(key) {
                return Some(told.str("error").map_or_else(|| Ok(told.clone()), |why| Err(why.to_owned())));
            }
        }
        None
    }
}

/// What became of words given for the agent of a Terminal's conversation
/// with [`give`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Given {
    /// The agent has them: the conversation's item. Also where the chat says
    /// "It may have arrived.", lost as they were typed: the person sees that
    /// in the conversation, with Send Again.
    Sent(String),
    /// They are in the conversation and go by themselves once they can: the
    /// item, and why they wait, as the chat tells the person. The person
    /// sees them there, and may take them back (Don't Send).
    Waiting(String, String),
    /// They are not given, or were not sent, and why: no conversation the
    /// chat can follow there, or the chat refused them.
    Refused(String),
}

/// How long [`give`] watches what becomes of the words, past the chat's
/// taking them.
const GIVING: Duration = Duration::from_secs(3);

/// Gives `words` for the agent of the conversation in Terminal `terminal`
/// of this computer, as a message written by `by` (a part's name, which the
/// person sees beside it), through the conversation's chat as a person's
/// message goes: its own program's, or one that follows the agent's own
/// program there, started for it as `moonship chat send` starts one. The
/// chat types them only while that agent has its Terminal in front with
/// nothing of the person's in its prompt, and keeps them in the
/// conversation meanwhile; nothing is ever written into a Terminal any
/// other way. They never go into a turn under way, even where the agent
/// could be steered: they wait their turn in the conversation's queue,
/// where the person sees them with the part's name and may send them at
/// once (Send Now is the person's). Every chat is reached, whatever its
/// agent; only the follower of an agent in its own program is limited to
/// Claude Code, Codex, Antigravity and Pi. A Terminal that holds no chat,
/// and no conversation of those four, or no agent at all, is not given
/// them: `Refused`, and nothing is kept.
///
/// It waits for the chat, some seconds and never more than a minute: call
/// it on a thread of its own, never on a window's or the Core's loop.
pub fn give(terminal: u32, words: &str, by: &str) -> Given {
    if words.trim().is_empty() {
        return Given::Refused("There are no words to give.".into());
    }
    let none = || Given::Refused(format!("Terminal {terminal} holds no chat Moonship can give words to. Open its agent as a chat to give it words: Claude Code, Codex, Antigravity and Pi can be given them in their own program too."));
    let Ok(stream) = reach(terminal) else { return none() };
    let by: String = by.chars().filter(|c| !c.is_control()).take(80).collect();
    // A program's words, not the person's: they carry its name, and lift
    // no pause the person's stop began.
    let mut line = match hello_as(stream, 0, if by.trim().is_empty() { "Moonship" } else { &by }, true) {
        Ok(line) => line,
        Err(why) => return Given::Refused(why),
    };
    let named = line.hello.str("agent").unwrap_or_default();
    let agent = title(named);
    // Words for Claude Code or Pi that go on in a Terminal are typed there;
    // a chat's own program and a server are sent them.
    let typed = line.state.flag("follows") && matches!(agent_of(named), Some(crate::agents::Agent::Claude | crate::agents::Agent::Pi));
    // Its item is told by the key it is sent with, also before the answer.
    let Ok(key) = journal::new_id() else { return Given::Refused("The words could not be given a key.".into()) };
    let request = giving(&key, words);
    if line.writer.write_all(format!("{}\n", request.text()).as_bytes()).is_err() {
        return Given::Refused("The chat ended the connection.".into());
    }
    let asked = Instant::now() + Duration::from_secs(30);
    let (mut id, mut until, mut state, mut item) = (None::<String>, asked, line.state.clone(), None::<J>);
    loop {
        if let (Some(id), Some(item)) = (&id, &item) {
            let why = item.str("why").filter(|why| !why.trim().is_empty()).map(str::to_owned);
            match item.str("state").unwrap_or_default() {
                "sent" | "unsure" => return Given::Sent(id.clone()),
                "failed" => return Given::Refused(why.unwrap_or_else(|| "It was not sent.".into())),
                "sending" if why.is_some() => return Given::Waiting(id.clone(), why.unwrap_or_default()),
                "waiting" => return Given::Waiting(id.clone(), why.or_else(|| busy(agent, terminal, &state, typed)).unwrap_or_else(|| "It waits in the conversation's queue.".into())),
                _ => {}
            }
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() || line.reader.get_ref().set_read_timeout(Some(left.max(Duration::from_millis(1)))).is_err() {
            break;
        }
        let Ok(value) = line.next() else { break };
        if value.str("re") == Some(key.as_str()) {
            if let Some(error) = value.str("error") {
                return Given::Refused(error.to_owned());
            }
            let Some(given) = value.str("id").filter(|given| !given.is_empty()) else { return Given::Refused("The chat did not say what it did with them.".into()) };
            (id, until) = (Some(given.to_owned()), Instant::now() + GIVING);
        }
        if let Some(now) = value.get("state") {
            state = now.clone();
        }
        if id.as_ref().is_some_and(|id| value.arr("gone").iter().any(|gone| gone.as_str() == Some(id.as_str()))) {
            return Given::Refused("They were taken back.".into());
        }
        if let Some(told) = value.arr("set").iter().rfind(|told| told.str("key") == Some(key.as_str()) && told.str("kind") == Some("user")) {
            item = Some(told.clone());
        }
    }
    let Some(id) = id else { return Given::Refused("The chat did not answer.".into()) };
    // Still on its way: why, as the chat's state tells it.
    let why = busy(agent, terminal, &state, typed).unwrap_or_else(|| match typed {
        true => format!("It is being typed into Terminal {terminal}."),
        false => format!("It is on its way to {agent} in Terminal {terminal}."),
    });
    Given::Waiting(id, why)
}

/// Why words wait while the agent is busy, as the chat's `state` tells it,
/// `typed` where they are typed into its Terminal: none where it is not.
fn busy(agent: &str, terminal: u32, state: &J, typed: bool) -> Option<String> {
    let goes = if typed { "typed" } else { "sent" };
    match state.str("phase").unwrap_or_default() {
        "asking" => Some(format!("{agent} in Terminal {terminal} asks something. It is {goes} once that is answered.")),
        "working" | "compacting" => Some(format!("{agent} in Terminal {terminal} is working. It is {goes} once it can take it.")),
        _ => None,
    }
}

/// The request [`give`] sends with `key`: after what goes on, never into
/// a turn under way.
fn giving(key: &str, words: &str) -> J {
    J::obj().with("key", key).with("do", "send").with("text", words).with("when", "after")
}

/// `moonship chat give TERMINAL [--by NAME] TEXT|-`: [`give`] for a
/// program, told in one line: `sent ID`, `waiting ID WHY` or `refused WHY`.
/// Ends 0 where the words are in the conversation, 1 where they are not.
/// Run in a Terminal, the words are that Terminal's, as `chat send` says
/// them, and `--by` is refused: a program there does not choose whose they
/// are. Outside one, `--by` names them as given; with none they are "A
/// program outside Moonship": the person reads that some program gave
/// them, which Moonship cannot tell from one they typed in a shell of
/// their own, rather than the computer's name, as if another sent them.
fn give_from_cli(terminal: &str, by: Option<&str>, text: &str) -> Result<u8, String> {
    let terminal: u32 = terminal.parse().map_err(|_| USAGE)?;
    // Who asked, as this computer's Core places this very process: the
    // chat names a program's words by its Terminal again, whatever it says.
    let (_, who) = crate::who::told_and_judged(Some(std::process::id()));
    if who == crate::who::Who::Older {
        return Err(crate::who::OLDER.into());
    }
    let by = match (who.person(), by) {
        (false, Some(_)) => return Err("Moonship cannot tell a person from a program inside a Terminal, so words given there are that Terminal's: --by is not for them.".into()),
        (false, None) => who.terminal().map_or_else(|| "A program in a Terminal".to_owned(), |terminal| format!("Terminal {terminal}")),
        (true, Some(by)) => by.to_owned(),
        (true, None) => "A program outside Moonship".to_owned(),
    };
    let text = if text == "-" {
        let mut all = String::new();
        std::io::stdin().take(talk::TEXT_MAX as u64 + 1).read_to_string(&mut all).map_err(|e| e.to_string())?;
        all
    } else {
        text.to_owned()
    };
    let one = |words: &str| words.replace(['\n', '\r'], " ");
    match give(terminal, &text, &by) {
        Given::Sent(id) => println!("sent {id}"),
        Given::Waiting(id, why) => println!("waiting {id} {}", one(&why)),
        Given::Refused(why) => {
            println!("refused {}", one(&why));
            return Ok(1);
        }
    }
    Ok(0)
}

/// Goes on with the agent's conversation in Terminal `id` as a chat, in a
/// new Tab in its place; prints the new Terminal.
fn continue_as_chat(id: &str) -> Result<u8, String> {
    let id = crate::terminal_id(id)?;
    match crate::cli::ask(&crate::wire::Request::AsChat { id }).map_err(|e| e.to_string())? {
        crate::wire::Reply::Opened { id } => {
            println!("{id}");
            Ok(0)
        }
        crate::wire::Reply::Failed { reason } => Err(reason),
        _ => Err("this Moonship cannot go on with it as a chat".into()),
    }
}

fn simple(id: &str, request: J) -> Result<u8, String> {
    connect(id, 0)?.ask(request)?;
    Ok(0)
}

/// Asks the person of the conversation this runs in whether it may go on on
/// the computer `to`, where that has what its agent lacks here. They say so in
/// a window or on a phone, or do not: nothing moves by this.
fn asks_to_go(to: &str, why: &str) -> Result<u8, String> {
    let terminal = std::env::var("MOONSHIP_TERMINAL").ok().filter(|id| id.parse::<u32>().is_ok()).ok_or("Run this in the Terminal of the conversation that is to go on there.")?;
    simple(&terminal, J::obj().with("do", "carry").with("ask", to).with("why", why))?;
    println!("Asked. The person sees it in this conversation, chooses the computer, and may say no. Nothing moves until they say yes, and then only once this turn is over: do what needs no other computer, or end the turn.");
    Ok(0)
}

/// Answers an ask: for a card that allows, CHOICE is one of its choices;
/// for questions, a JSON object of answers, or the choice for its one
/// question; for a server's form, a JSON object of its fields, or decline.
fn answer(id: &str, ask: &str, choice: &str) -> Result<u8, String> {
    let mut line = connect(id, 0)?;
    let item = line.ask(J::obj().with("do", "item").with("id", ask))?.get("item").cloned().unwrap_or_default();
    let request = J::obj().with("do", "answer").with("ask", ask);
    let request = if item.str("of") == Some(form::FORM)
        && let Some(filled @ J::Obj(_)) = J::parse(choice)
    {
        request.with("form", filled)
    } else if item.str("of") == Some("choose") {
        let answers = match J::parse(choice) {
            Some(answers @ J::Obj(_)) => answers,
            _ => {
                let question = item.arr("questions").first().and_then(|q| q.str("id")).unwrap_or_default().to_owned();
                J::obj().with(&question, J::Arr(vec![J::from(choice)]))
            }
        };
        request.with("answers", answers)
    } else {
        request.with("choice", choice)
    };
    line.ask(request)?;
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    #[test]
    fn a_chat_that_lets_a_line_go_before_it_says_what_it_is_is_greeted_again() {
        let dir = std::env::temp_dir().join(format!("ms-greets-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("chat");
        let opens = || UnixStream::connect(&path).map_err(|e| e.to_string());
        let listener = UnixListener::bind(&path).unwrap();
        let chat = std::thread::spawn(move || {
            let mut lines = listener.incoming().map(Result::unwrap);
            lines.by_ref().take(2).for_each(drop);
            let mut line = lines.next().unwrap();
            line.write_all(b"{\"hello\":1,\"chat\":\"c1\"}\n{\"ready\":true}\n").unwrap();
            line
        });
        assert_eq!(greets(opens, 0).ok().unwrap().hello.str("chat"), Some("c1"));
        drop(chat.join().unwrap());
        // That program has ended: there is nobody to greet.
        assert!(greets(opens, 0).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}

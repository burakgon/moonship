//! Who asked: a person, or a program. One answer for every part, the
//! Core's, from the process at the other end of a request; and one table
//! of what only a person asks, which the Core reads for what comes to it
//! and the Bridge for what goes from this computer to another.
//!
//! Where Moonship cannot find out who asked, it was a program. A person
//! loses nothing by it: the App, a phone and another computer's Bridge are
//! persons. It keeps an agent's ordinary commands from doing what only a
//! person should; a program that leaves its session on purpose (`setsid`,
//! a launchd or systemd job, a second login over ssh) passes, and a
//! program of the person's own account can write the files these guard.
use crate::sys::Pid;
use crate::sys::Waits as _;
use crate::wire::Request;

/// Who asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Who {
    /// A person: the App, a phone or another computer through its Bridge,
    /// or a shell outside Moonship's Terminals.
    Person,
    /// A program in a Terminal, by its number where it is known.
    Program(Option<u32>),
    /// A program inside tmux, screen or another server of terminals, whose
    /// panes have sessions and terminals of their own.
    Multiplexed,
    /// One Moonship could not see, taken for a program.
    Unseen,
    /// This computer's Core did not answer: taken for a program, and asked
    /// again the next time.
    Silent,
    /// This computer's Core is of before 0.29, as between an update and
    /// its restart: taken for a program, and asked again the next time.
    Older,
}

/// What is said where this computer's Core is older than the program that
/// asks it who asked.
pub const OLDER: &str = "This computer's Moonship has not restarted since it was updated. Quit and reopen Moonship, then try again.";

/// What the person is told where a request came from inside tmux or screen.
pub const INSIDE: &str = "A shell inside tmux or screen counts as a program here. Use the App, or a shell outside it.";

impl Who {
    pub fn person(self) -> bool {
        self == Who::Person
    }

    /// The Terminal a program works for, where it is known: never a person.
    pub fn terminal(self) -> Option<u32> {
        match self {
            Who::Program(terminal) => terminal,
            _ => None,
        }
    }

    /// The refusal of what `cannot` names, to anyone but a person.
    pub fn refuse(self, cannot: &str) -> Result<(), String> {
        if self.person() { Ok(()) } else { Err(self.refusal(cannot)) }
    }

    /// Whether the answer stands for the process from now on: one where
    /// this computer's Core said nothing, or is older, is asked again.
    pub fn lasting(self) -> bool {
        !matches!(self, Who::Silent | Who::Older)
    }

    /// The words that refuse what `cannot` names: one family, which says
    /// what to do. Inside a Terminal they are true to a person who typed
    /// the command too, as Moonship cannot tell the two apart there.
    pub fn refusal(self, cannot: &str) -> String {
        match self {
            Who::Multiplexed => format!("A program cannot {cannot}. {INSIDE}"),
            Who::Unseen | Who::Silent => format!("Moonship could not see who asked to {cannot}, so it took this for a program. Use the App."),
            Who::Older => OLDER.to_owned(),
            Who::Person | Who::Program(_) => format!("Moonship cannot tell a person from a program inside a Terminal, so nothing there can {cannot}. Use the App, or a shell outside Moonship."),
        }
    }

    /// As the Core tells it to a Bridge of its own computer.
    pub fn word(self) -> String {
        match self {
            Who::Person => "person".into(),
            Who::Program(Some(terminal)) => format!("terminal {terminal}"),
            Who::Program(None) => "program".into(),
            Who::Multiplexed => "multiplexed".into(),
            Who::Unseen => "unseen".into(),
            Who::Silent => "silent".into(),
            Who::Older => "older".into(),
        }
    }

    /// What `word` told; one that does not read was not seen.
    pub fn parse(word: &str) -> Who {
        match word.split_once(' ') {
            Some(("terminal", number)) => number.parse().map_or(Who::Unseen, |terminal| Who::Program(Some(terminal))),
            _ => match word {
                "person" => Who::Person,
                "program" => Who::Program(None),
                "multiplexed" => Who::Multiplexed,
                "silent" => Who::Silent,
                "older" => Who::Older,
                _ => Who::Unseen,
            },
        }
    }
}

/// Who process `pid` is, as this computer's Core tells it to a process of
/// this computer that is not the Core: a Bridge for the peer of its own
/// socket, a chat's program for one of its clients. Where no Keeper runs
/// in the runtime folder, its processes alone tell (`judge` with no
/// Terminal known). Where the Core does not answer, is older or answers
/// what does not read, a program. A person is never one below a Keeper of
/// any Moonship, whichever folder it serves, as the system tells its
/// processes: the folder is the asker's to name (`MOONSHIP_RUNTIME_DIR`),
/// and one of its own, empty or with a Core of its own, must not make a
/// program in a Terminal a person (0.30). It may wait seconds for the
/// Core: the Bridge asks on a thread of its own; a chat's program as a
/// client comes, and again only while the Core could not tell.
pub fn told(pid: Option<u32>) -> Who {
    use std::time::Duration;
    let runtime = crate::runtime::Runtime::locate();
    let keeper = std::fs::read_to_string(runtime.keeper_pid_file()).ok().and_then(|text| text.trim().parse::<Pid>().ok());
    if keeper.is_none_or(|keeper| keeper <= 1 || crate::sys::process(keeper).is_none()) {
        return judge(pid, &Processes);
    }
    let Some(asker) = pid else { return Who::Unseen };
    let Ok(Some(mut core)) = crate::cli::local_connection(false) else { return Who::Silent };
    let _ = core.reads_within(Some(Duration::from_secs(3)));
    let _ = core.writes_within(Some(Duration::from_secs(3)));
    match answered(crate::cli::exchange(&mut core, &Request::Who { pid: asker }).ok()) {
        // Whatever Core the folder holds, the processes tell too.
        Who::Person => judge(pid, &Processes),
        told => told,
    }
}

/// Whether process `pid` is a Keeper of Moonship, of any runtime folder:
/// Moonship's program run as `keeper`, as the App, a command and launchd
/// start one and each Handoff runs it again. One that only looks like one
/// makes the processes below it programs, never a person.
pub(crate) fn is_keeper(pid: Pid) -> bool {
    is_moonship(pid, "keeper")
}

/// Whether process `pid` is a Core, as its Keeper starts one.
pub(crate) fn is_core(pid: Pid) -> bool {
    is_moonship(pid, "core")
}

fn is_moonship(pid: Pid, role: &str) -> bool {
    let arguments = crate::sys::arguments(pid);
    matches!(arguments.as_slice(), [file, is] if is == role && std::path::Path::new(file).file_name().is_some_and(|name| name == "moonship"))
}

/// This computer's processes as the system tells them, and no Terminal:
/// what `told` judges by where no Core of the folder could.
struct Processes;

impl Seen for Processes {
    fn terminal(&self, _: Pid) -> Option<u32> {
        None
    }
    fn keeper(&self, _: Pid) -> bool {
        false
    }
    fn other_keeper(&self, pid: Pid) -> bool {
        is_keeper(pid)
    }
    fn core(&self, _: Pid) -> bool {
        false
    }
    fn parent(&self, pid: Pid) -> Option<Pid> {
        crate::sys::parent(pid)
    }
    fn names(&self, pid: Pid) -> Vec<String> {
        let name = crate::sys::process(pid).map(|process| process.name);
        let path = crate::sys::program_path(pid).and_then(|path| Some(path.file_name()?.to_str()?.to_owned()));
        name.into_iter().chain(path).collect()
    }
    fn session(&self, pid: Pid) -> Option<Pid> {
        crate::sys::session(pid)
    }
    fn of_session(&self, _: Pid) -> Option<u32> {
        None
    }
    fn ended(&self, _: Pid) -> bool {
        false
    }
    fn borrowed(&self, _: Pid, _: bool) -> Option<u32> {
        None
    }
}

/// What this computer's Core tells of process `pid` (`told`), and who it
/// is then: the Core's answer, or, from a Core of 0.28 alone, the judgement
/// of 0.28 (`judgement_of_0_28`). A chat's program asks so, where a
/// person's own window must never be locked out of an answer.
pub fn told_and_judged(pid: Option<u32>) -> (Who, Who) {
    let told = told(pid);
    (told, or_judged(told, || judgement_of_0_28(pid)))
}

/// `told`, unless it is a Core of 0.28's answer: then what `judge` says.
/// With any other answer `judge` is never asked.
fn or_judged(told: Who, judge: impl FnOnce() -> Who) -> Who {
    if told == Who::Older { judge() } else { told }
}

/// The judgement of Moonship 0.28 kept for Cores of 0.28, which answer
/// Who as a request they do not know (`Who::Older`), and asked for those
/// alone (`or_judged`): it goes when those are no longer met. Who process
/// `pid` is by its processes, as the chat of 0.28 judged a client: a
/// program where this computer's Keeper is among its parents (a
/// Terminal's process, or one the Core started), where it runs any program
/// but Moonship's own, or where its session is one a Terminal's program
/// began; a person otherwise, as Moonship's own program outside every
/// Terminal is (the window, a command from a shell outside, the Bridge for
/// a phone or another computer). One it cannot place (no pid, a process
/// gone, a parent it cannot read) stays `Who::Older`. A program that leaves
/// its session on purpose passes, as in 0.28.
fn judgement_of_0_28(pid: Option<u32>) -> Who {
    use crate::sys;
    let runtime = crate::runtime::Runtime::locate();
    let keeper = std::fs::read_to_string(runtime.keeper_pid_file()).ok().and_then(|text| text.trim().parse::<Pid>().ok());
    let (Some(keeper), Some(pid)) = (keeper.filter(|keeper| *keeper > 1), pid.and_then(|pid| Pid::try_from(pid).ok()).filter(|pid| *pid > 1)) else {
        return Who::Older;
    };
    let mut at = pid;
    for _ in 0..64 {
        if at == keeper {
            return Who::Program(None);
        }
        match sys::process(at) {
            Some(process) if process.parent <= 1 => {
                if !crate::chat::moonship_peer(Some(pid as u32)) {
                    return Who::Program(None);
                }
                let begun = sys::session(pid).is_some_and(|session| sys::children(keeper).contains(&session));
                return if begun { Who::Program(None) } else { Who::Person };
            }
            Some(process) if process.parent != at => at = process.parent,
            _ => return Who::Older,
        }
    }
    Who::Older
}

/// What the Core's answer to `Request::Who` tells; none where it did not
/// answer.
fn answered(reply: Option<crate::wire::Reply>) -> Who {
    match reply {
        Some(crate::wire::Reply::Text { text }) => Who::parse(&text),
        // A Core of before 0.29 knows no such request.
        Some(crate::wire::Reply::Failed { reason }) if reason == "malformed request" => Who::Older,
        Some(_) => Who::Unseen,
        None => Who::Silent,
    }
}

/// What a request needs of who asks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    /// Anyone, a program as well as a person.
    Anyone,
    /// A person alone; `cannot` names it in a refusal.
    Person(&'static str),
    /// A person, or a program for its own Terminal's row, which the part
    /// that answers decides. Nothing on another computer is a program's
    /// own: on the way there it is a person's alone.
    Own(&'static str),
    /// Anyone, a program's with `word` among its words at `at` (after the
    /// last where none), so that the computer that answers takes it for a
    /// program's: added by the Bridge on the way to another computer.
    Marked { word: &'static str, at: Option<usize> },
}

/// One line of the table: a request by its tag and its first words, what
/// it needs where it has at least `least` words and `only` says so of them.
pub struct Line {
    /// Its tag on the wire.
    pub tag: u8,
    /// Its first words; `*` stands for any one.
    pub words: &'static [&'static str],
    /// How many words it has at least: a change, where fewer only read.
    pub least: usize,
    /// What its words must also be, where words alone do not tell.
    pub only: Option<fn(&[&str]) -> bool>,
    pub need: Need,
}

/// Every request that a program may not make as a person does, by part. A
/// part adds its lines here, under its name; the Core answers by them, and
/// the Bridge refuses by them before a request goes to another computer.
/// What is not here anyone asks.
pub const TABLE: &[Line] = &[
    // sidebar. The list: a program puts away, snoozes and brings back its own row,
    // and posts as its own Terminal; the rest is a person's.
    line(Request::LIST_TAG, &["archive"], 2, Need::Person("archive a workspace")),
    line(Request::LIST_TAG, &["mute"], 3, Need::Person("mute a row")),
    line(Request::LIST_TAG, &["read"], 2, Need::Person("mark notifications read")),
    line(Request::LIST_TAG, &["unread"], 2, Need::Person("mark a notification unread")),
    line(Request::LIST_TAG, &["seen"], 2, Need::Person("mark an answer seen")),
    line(Request::LIST_TAG, &["unseen"], 2, Need::Person("mark an answer unread")),
    line(Request::LIST_TAG, &["keep"], 3, Need::Person("keep a row from being marked as Done")),
    line(Request::LIST_TAG, &["cut"], 2, Need::Person("leave what was cut off")),
    line(Request::LIST_TAG, &["done"], 2, Need::Own("put away another Terminal's row")),
    line(Request::LIST_TAG, &["snooze"], 3, Need::Own("snooze another Terminal's row")),
    line(Request::LIST_TAG, &["restore"], 2, Need::Own("bring back another Terminal's row")),
    line(Request::LIST_TAG, &["notify"], 2, Need::Own("post a notification in another Terminal's name")),
    // That the person wrote in a chat: its own program says it.
    line(Request::LIST_TAG, &["wrote"], 2, Need::Own("say that you wrote in another Terminal")),
    // And how a chat stands, for its row.
    line(Request::LIST_TAG, &["chat"], 2, Need::Own("speak for the chat of another Terminal")),
    // updates. One that asks something is answered in its Terminal, which
    // comes in front of the person: theirs to ask for.
    line(Request::UPDATES_TAG, &["show"], 2, Need::Person("bring an update's Terminal to the front")),
    // And Moonship on another computer is a person's, as it is of `bridge install`.
    Line { tag: Request::UPDATES_TAG, words: &["start"], least: 2, only: Some(update_elsewhere), need: Need::Person(crate::bridge::PUT) },
    // agents set up. What Moonship puts among an agent's own files is the
    // person's to allow, for every computer: a program asks how it stands,
    // and has it looked at.
    Line { tag: Request::SETUP_TAG, words: &["*"], least: 1, only: Some(set_up_by_a_person), need: Need::Person(SET_UP) },
    // alerts. Who is told what every agent here says, and that somebody is
    // at the desk: an address of its own would carry a program all of it.
    line(Request::LIST_TAG, &["alerts"], 1, Need::Person(crate::alerts::CANNOT)),
    line(Request::LIST_TAG, &["used"], 1, Need::Person("say that somebody uses a window")),
    // projects. A project's settings, variables, place, setup and files, asked of
    // this computer's Core by the command that does them, or of another
    // computer itself.
    line(Request::PROJECTS_TAG, &["settings-access"], 1, Need::Person(SETTINGS)),
    line(Request::PROJECTS_TAG, &["setup-access"], 1, Need::Person("change a project's setup")),
    line(Request::PROJECTS_TAG, &["upload-access"], 1, Need::Person("send files to another computer")),
    line(Request::PROJECTS_TAG, &["settings"], 3, Need::Person(SETTINGS)),
    line(Request::PROJECTS_TAG, &["value"], 3, Need::Person("read a project's variables")),
    line(Request::PROJECTS_TAG, &["relocate"], 3, Need::Person("move a project")),
    line(Request::PROJECTS_TAG, &["relocated"], 1, Need::Person("move a project")),
    line(Request::PROJECTS_TAG, &["remove"], 2, Need::Person("remove a project")),
    // A list that does not read is the person's to put aside.
    line(Request::PROJECTS_TAG, &["recover"], 2, Need::Person("put the list of projects aside")),
    // Which repositories a project has: every agent started in it works in
    // all of them.
    line(Request::PROJECTS_TAG, &["repositories"], 3, Need::Person(REPOSITORIES)),
    line(Request::PROJECTS_TAG, &["repository-add"], 1, Need::Person(REPOSITORIES)),
    line(Request::PROJECTS_TAG, &["repository-remove"], 1, Need::Person(REPOSITORIES)),
    line(Request::PROJECTS_TAG, &["repositories-gone"], 1, Need::Person(REPOSITORIES)),
    line(Request::PROJECTS_TAG, &["rows-seen"], 1, Need::Person(REPOSITORIES)),
    line(Request::PROJECTS_TAG, &["join"], 1, Need::Person(JOIN)),
    line(Request::PROJECTS_TAG, &["repository-join"], 1, Need::Person(JOIN)),
    line(Request::PROJECTS_TAG, &["setup"], 3, Need::Person("change a project's setup")),
    // A conversation without a project goes to one, as a page asks it, and
    // back: its agent begins again there, in a folder a person trusts.
    line(Request::PROJECTS_TAG, &["turn"], 1, Need::Person(TURN)),
    line(Request::PROJECTS_TAG, &["turn-undo"], 1, Need::Person(TURN)),
    line(Request::PROJECTS_TAG, &["turn-access"], 1, Need::Person(TURN)),
    // Of several agents on one task, whose work goes on.
    line(Request::PROJECTS_TAG, &["abreast"], 3, Need::Person(KEEP)),
    // An old conversation goes for good, with all that was said in it.
    line(Request::PROJECTS_TAG, &["conversation-delete"], 1, Need::Person("delete a conversation")),
    line(Request::PROJECTS_TAG, &["conversation-access"], 1, Need::Person("delete a conversation")),
    line(Request::PROJECTS_TAG, &["awake"], 2, Need::Person("change when a computer is kept awake")),
    // What an agent asleep would lose is a person's to give up.
    line(Request::PROJECTS_TAG, &["sleep", "*", "knowing"], 3, Need::Person("put an agent to sleep that would lose something")),
    line(Request::PROJECTS_TAG, &["sleep-look", "*", "knowing"], 3, Need::Person("put an agent to sleep that would lose something")),
    // And one at work, ended because it heard no Stop.
    line(Request::PROJECTS_TAG, &["sleep-look", "*", "hard"], 3, Need::Person("end an agent at work")),
    line(Request::PROJECTS_TAG, &["sleep-hard"], 1, Need::Person("end an agent at work")),
    line(Request::PROJECTS_TAG, &["upload"], 1, Need::Person("send files to another computer")),
    line(Request::PROJECTS_TAG, &["upload-part"], 1, Need::Person("send files to another computer")),
    line(Request::PROJECTS_TAG, &["start-keys"], 1, Need::Person("hand over a key")),
    line(Request::PROJECTS_TAG, &["left-file"], 1, Need::Person("send files to another computer")),
    // All of a conversation with its code: an agent may ask its person for it.
    line(Request::PROJECTS_TAG, &["carry-access"], 1, Need::Person(CARRY)),
    line(Request::PROJECTS_TAG, &["carry"], 1, Need::Person(CARRY)),
    line(Request::PROJECTS_TAG, &["carry-part"], 1, Need::Person(CARRY)),
    line(Request::PROJECTS_TAG, &["carry-open"], 1, Need::Person(CARRY)),
    line(Request::PROJECTS_TAG, &["carry-over"], 1, Need::Person(CARRY)),
    // A project is made, brought or added for anyone. That a program ordered it
    // goes with it: what is private on another computer it cannot offer.
    Line { tag: Request::PROJECTS_TAG, words: &["begin"], least: 3, only: Some(begun), need: Need::Marked { word: crate::tasks::BY_PROGRAM, at: None } },
    // actions. What runs by itself, and a key a repository brings: a person's.
    // The rest of a change of actions a program makes as a program.
    Line { tag: Request::PROJECTS_TAG, words: &["actions-access"], least: 1, only: None, need: Need::Person(crate::projects::actions::CANNOT) },
    Line { tag: Request::PROJECTS_TAG, words: &["actions", "*"], least: 3, only: Some(actions_by_a_person), need: Need::Person(crate::projects::actions::CANNOT) },
    Line { tag: Request::PROJECTS_TAG, words: &["actions", "*"], least: 3, only: Some(actions_changed), need: Need::Marked { word: crate::projects::actions::BY_PROGRAM, at: Some(2) } },
    // profiles. What every later start of the person's agents runs with.
    // Reading them stays open, without the values of their variables.
    line(Request::PROFILES_TAG, &["add"], 1, Need::Person("change a profile")),
    line(Request::PROFILES_TAG, &["set"], 1, Need::Person("change a profile")),
    line(Request::PROFILES_TAG, &["remove"], 1, Need::Person("change a profile")),
    line(Request::PROFILES_TAG, &["rename"], 1, Need::Person("change a profile")),
    line(Request::PROFILES_TAG, &["values"], 1, Need::Person("read a profile's variables")),
    line(Request::PROFILES_TAG, &["value"], 1, Need::Person("read a profile's variables")),
    line(Request::PROFILES_TAG, &["always"], 3, Need::Person("change what a project starts with")),
    line(Request::PROFILES_TAG, &["sign-in"], 1, Need::Person("sign in to an account")),
    line(Request::PROFILES_TAG, &["sign-in-over"], 1, Need::Person("sign in to an account")),
    // MCP servers. What every agent of the person is given, with keys in it:
    // each word but `list`, which tells no value, is a person's.
    line(Request::PROFILES_TAG, &["mcp-access"], 1, Need::Person(crate::mcp_list::asked::CANNOT)),
    Line { tag: Request::PROFILES_TAG, words: &["mcp"], least: 1, only: Some(crate::mcp_list::asked::needs_person), need: Need::Person(crate::mcp_list::asked::CANNOT) },
    // The browser's profiles: which there are, and which agents may use each.
    // Their names are anyone's to read, and every change is a person's.
    Line { tag: Request::PROFILES_TAG, words: &["browser"], least: 1, only: Some(crate::app::browser_profiles::needs_person), need: Need::Person(crate::app::browser_profiles::CANNOT) },
    // tasks. Only a person takes a run's turn: the clock's own run, which it
    // starts outside every Terminal, is one. A program's change of a task is
    // marked as a program's wherever it goes; the computer the tasks are on
    // decides by who made the task (`tasks::caller`). `tasks-access` asks who
    // asks, and is answered to anyone.
    line(Request::PROJECTS_TAG, &["tasks-take"], 1, Need::Person("take a scheduled task's turn")),
    Line { tag: Request::PROJECTS_TAG, words: &["tasks", "*"], least: 2, only: Some(tasks_changed), need: Need::Marked { word: crate::tasks::BY_PROGRAM, at: None } },
    // issues. An earlier Moonship on another computer still files and changes
    // them: what shows on GitHub, or throws a draft away, goes on to it from
    // a program marked as a program's, and it makes a draft of it, or
    // refuses. Reading is anyone's.
    Line { tag: Request::PROJECTS_TAG, words: &["issues", "*"], least: 2, only: Some(issues_public), need: Need::Marked { word: crate::tasks::BY_PROGRAM, at: None } },
    // pulls. What speaks for the person on GitHub, or cannot be taken back,
    // is a person's: a review, a merge of any kind, closing, deleting,
    // editing, labels and reviewers, ready or draft, resolving, reruns, the
    // Viewed ticks and reactions, opening a pull request, and what the
    // watcher tells the agent or what comments the person read. A comment,
    // a reply and a comment on a line sent at once go on from a program
    // marked as a program's, and say so where they are posted. Any act not
    // named is a person's (0.31). Reading is anyone's.
    Line { tag: Request::PROJECTS_TAG, words: &["pull-do"], least: 4, only: Some(pull_by_a_person), need: Need::Person(PULL_PERSON) },
    Line { tag: Request::PROJECTS_TAG, words: &["pull-do"], least: 4, only: Some(pull_said), need: Need::Marked { word: crate::tasks::BY_PROGRAM, at: None } },
    line(Request::PROJECTS_TAG, &["pull-access"], 1, Need::Person(PULL_PERSON)),
    line(Request::PROJECTS_TAG, &["pull-watch"], 3, Need::Person("change what an agent is told of a pull request")),
    line(Request::PROJECTS_TAG, &["pull-shown"], 3, Need::Person("say which comments the person has read")),
    line(Request::PROJECTS_TAG, &["pr"], 6, Need::Person("open a pull request in your name")),
    // changes. What leaves this computer in the person's name or cannot be
    // taken back is a person's: a repository made on GitHub, private or
    // public; a push that replaces a remote branch; a stash dropped; files
    // and a hunk thrown away. The rest a program can do with git itself
    // (0.31). Reading, and a publish's preview, are anyone's.
    // Both kinds: a project's folder's (`publish FOLDER VISIBILITY [NAME]`)
    // and a workspace's (`publish ID NAME VISIBILITY`).
    line(Request::PROJECTS_TAG, &["publish"], 3, Need::Person(PUBLISH_PERSON)),
    line(Request::PROJECTS_TAG, &["publish-access"], 1, Need::Person(PUBLISH_PERSON)),
    Line { tag: Request::PROJECTS_TAG, words: &["push"], least: 4, only: Some(push_replaces), need: Need::Person(GIT_PERSON) },
    line(Request::PROJECTS_TAG, &["stash-drop"], 3, Need::Person(GIT_PERSON)),
    line(Request::PROJECTS_TAG, &["discard"], 3, Need::Person(GIT_PERSON)),
    line(Request::PROJECTS_TAG, &["discard-hunk"], 5, Need::Person(GIT_PERSON)),
    line(Request::PROJECTS_TAG, &["git-access"], 1, Need::Person(GIT_PERSON)),
    // helpers. The person's own answer, and a Helper or a tab they start.
    line(CONSULT, &["human-reply"], 1, Need::Person("answer for the person")),
    line(CONSULT, &["continue"], 1, Need::Person("answer for the person")),
    line(CONSULT, &["in-chat"], 1, Need::Person("answer for the person")),
    line(CONSULT, &["start"], 1, Need::Person("start a Helper")),
    line(AGENT_TAB, &[], 0, Need::Person("open an agent tab")),
    // The gate of a Terminal: while it is shut nothing a person types goes in.
    line(Request::GATE_TAG, &[], 0, Need::Person("hold back what is typed in a Terminal")),
    // Which conversation a Terminal shows, where its agent does not tell: a
    // message of the person's goes there.
    line(Request::SHOWS_TAG, &[], 0, Need::Person("say what a Terminal shows")),
    // The far end of a Bridge in the login at the screen, where the person's
    // keychain is open (ADR-0067): the Core begins one for nobody else, as
    // whatever the Core begins counts as a person's.
    line(Request::FAR_END_TAG, &[], 0, Need::Person("have a Bridge served in this login")),
    // Which phone reaches which computer is a person's to say, and what only
    // a phone does is theirs who holds it.
    line(Request::NETWORK_TAG, &[], 0, Need::Person(crate::network::phone::CANNOT)),
    // Hearing is a person's: their microphone, and models that can fill a
    // disk. Every word of it, listing too.
    line(Request::HEAR_TAG, &[], 0, Need::Person(crate::hear::CANNOT)),
    line(Request::HEAR_SOUND_TAG, &[], 0, Need::Person(crate::hear::CANNOT)),
    // Talking heard elsewhere (0.30): who hears, its keys and what it hears
    // are a person's, every word of it (ADR 0047): a program would spend or
    // replace their key.
    line(Request::VOICE_TAG, &[], 0, Need::Person(crate::hearing::CANNOT)),
    // The pages of this computer's browser: an agent asks for them with
    // `do`, as `moonship browser` does. What a window tells of them, and is
    // asked of them, is a person's window's.
    Line { tag: Request::BROWSER_TAG, words: &[], least: 0, only: Some(as_a_window), need: Need::Person(crate::browser::CANNOT) },
    // What such a page loads goes out from the other computer: to its own
    // servers and to all of its network.
    line(Request::PREVIEW_TAG, &["reach"], 1, Need::Person(crate::bridge::preview::CANNOT)),
];

const fn line(tag: u8, words: &'static [&'static str], least: usize, need: Need) -> Line {
    Line { tag, words, least, only: None, need }
}

/// The tags of a Helper's requests and of an agent tab, by which the table
/// knows them.
const CONSULT: u8 = 40;
/// A Helper's request as a Moonship of before 0.18 sends it: read as 40.
const LEGACY_CONSULT: u8 = 38;
const AGENT_TAB: u8 = 54;

/// Whether a request with `tag` may be one the table names: a Bridge holds
/// such a request whole on the way to another computer, to read it first.
/// Made of the table itself, so that a part's new line is never missed.
pub fn gated(tag: u8) -> bool {
    tag == LEGACY_CONSULT || TABLE.iter().any(|line| line.tag == tag)
}

fn update_elsewhere(words: &[&str]) -> bool {
    words[1..].iter().any(|word| crate::updates::Entry::from_asked(word).is_some_and(|entry| !entry.on.is_empty()))
}

/// As a refusal names it.
pub const SET_UP: &str = "say whether agents are set up for Moonship";

fn set_up_by_a_person(words: &[&str]) -> bool {
    !matches!(words, ["status" | "look"])
}

fn as_a_window(words: &[&str]) -> bool {
    words.first() != Some(&"do")
}

fn actions_by_a_person(words: &[&str]) -> bool {
    crate::projects::actions::needs_person(&words[2..])
}

fn actions_changed(words: &[&str]) -> bool {
    !matches!(words[2..], [] | ["run", ..]) && words[2] != crate::projects::actions::BY_PROGRAM
}

/// An order for a project, not yet marked as a program's.
fn begun(words: &[&str]) -> bool {
    !words.contains(&crate::tasks::BY_PROGRAM)
}

/// A change of scheduled tasks, not yet marked as a program's: what only
/// reads is anyone's.
fn tasks_changed(words: &[&str]) -> bool {
    !matches!(words.get(1), None | Some(&("list" | "show" | "history" | "when" | "conversation"))) && !words.contains(&crate::tasks::BY_PROGRAM)
}

/// What of issues shows on GitHub or throws a draft away, not yet marked as
/// a program's.
fn issues_public(words: &[&str]) -> bool {
    matches!(words.get(1), Some(&("new" | "comment" | "close" | "reopen" | "assign" | "unassign" | "label" | "drop-draft" | "assignee" | "milestone" | "edit"))) && !words.contains(&crate::tasks::BY_PROGRAM)
}

/// What the refusal of a publish says it was, and of a step of the Changes
/// panel that cannot be taken back.
pub const PUBLISH_PERSON: &str = "make a repository on GitHub in your name";
pub const GIT_PERSON: &str = "throw away or replace work in your name";

/// A push that takes the remote branch's place.
fn push_replaces(words: &[&str]) -> bool {
    words.get(3) == Some(&"replace")
}

/// What the refusal of a change of a project's settings says it was.
pub(crate) const SETTINGS: &str = "change a project's settings or read its variables";

/// What the refusal of a choice among several agents on one task says it was.
pub(crate) const KEEP: &str = "choose which agent's work is kept";

/// What the refusal of a change of a project's repositories says it was.
const REPOSITORIES: &str = "change which repositories a project has";

/// What the refusal of a repository for a piece of work says it was.
const JOIN: &str = "give a workspace another repository";

/// What the refusal of a conversation's going to a project says it was.
const TURN: &str = "turn a conversation into a project";

/// The same for one that goes on on another computer.
const CARRY: &str = "have a conversation go on on another computer";

/// What the refusal of a pull request's act says it was.
const PULL_PERSON: &str = "act on a pull request in your name";

/// The acts of a pull request a program may fairly do, marked as its own:
/// a comment, a reply to a thread, a comment on a line sent at once (not
/// one added to the person's pending review).
fn pull_said_any(words: &[&str]) -> bool {
    match words.get(3) {
        Some(&("comment" | "reply")) => true,
        Some(&"line") => words.get(7) == Some(&"now"),
        _ => false,
    }
}

fn pull_said(words: &[&str]) -> bool {
    pull_said_any(words) && !words.contains(&crate::tasks::BY_PROGRAM)
}

/// Every other act: a person's, whatever it is called.
fn pull_by_a_person(words: &[&str]) -> bool {
    !pull_said_any(words)
}

/// A request as the table reads it: its tag, and its words.
fn read(request: &Request) -> Option<(u8, Vec<&str>)> {
    use crate::consult::Call;
    fn strs(words: &[String]) -> Vec<&str> {
        words.iter().map(String::as_str).collect()
    }
    Some(match request {
        Request::List(words) => (Request::LIST_TAG, strs(words)),
        Request::Updates(words) => (Request::UPDATES_TAG, strs(words)),
        Request::Setup(words) => (Request::SETUP_TAG, strs(words)),
        Request::Profiles { words } => (Request::PROFILES_TAG, strs(words)),
        Request::Projects(call) => {
            let mut words = strs(&call.0);
            // A window's list, as it asks it, is the list.
            if matches!(words.first(), Some(&("with-titles" | "with-tasks" | "with-temps"))) {
                words.remove(0);
            }
            (Request::PROJECTS_TAG, words)
        }
        Request::Consult(call) | Request::LegacyConsult(call) => (
            CONSULT,
            vec![match call {
                Call::HumanReply { .. } => "human-reply",
                Call::Continue { .. } => "continue",
                Call::InChat { .. } => "in-chat",
                Call::Start { .. } | Call::StartTab { .. } | Call::StartIn { .. } => "start",
                _ => return None,
            }],
        ),
        Request::AgentTab(_) => (AGENT_TAB, Vec::new()),
        Request::Gate { .. } => (Request::GATE_TAG, Vec::new()),
        Request::Shows { .. } => (Request::SHOWS_TAG, Vec::new()),
        Request::FarEnd { .. } => (Request::FAR_END_TAG, Vec::new()),
        Request::Network(words) => (Request::NETWORK_TAG, strs(words)),
        Request::Hear(words) => (Request::HEAR_TAG, strs(words)),
        Request::HearSound(_) => (Request::HEAR_SOUND_TAG, Vec::new()),
        Request::Voice { words, .. } => (Request::VOICE_TAG, strs(words)),
        Request::Browser { words, .. } => (Request::BROWSER_TAG, strs(words)),
        Request::Preview { service } => (Request::PREVIEW_TAG, if *service == crate::bridge::preview::REACH { vec!["reach"] } else { Vec::new() }),
        _ => return None,
    })
}

/// What `request` needs of who asks it, by the table.
pub fn need(request: &Request) -> Need {
    let Some((tag, words)) = read(request) else { return Need::Anyone };
    TABLE
        .iter()
        .find(|line| {
            line.tag == tag
                && words.len() >= line.least.max(line.words.len())
                && line.words.iter().zip(&words).all(|(want, word)| *want == "*" || want == word)
                && line.only.is_none_or(|only| only(&words))
        })
        .map_or(Need::Anyone, |line| line.need)
}

/// `request` as it goes on from a program: refused with the words for
/// `who`, or with the mark its line asks for.
pub fn for_program(request: &Request, who: Who) -> Result<Option<Request>, String> {
    match need(request) {
        Need::Anyone => Ok(None),
        Need::Person(cannot) | Need::Own(cannot) => Err(who.refusal(cannot)),
        Need::Marked { word, at } => {
            let Request::Projects(call) = request else { return Ok(None) };
            let mut words = call.0.clone();
            words.insert(at.unwrap_or(words.len()).min(words.len()), word.to_owned());
            Ok(Some(Request::Projects(crate::projects::Call(words))))
        }
    }
}

/// What a computer tells of its processes, as `judge` asks it.
pub(crate) trait Seen {
    /// The live Terminal whose program `pid` is, or whose conversation it
    /// shows from the background.
    fn terminal(&self, pid: Pid) -> Option<u32>;
    /// Whether `pid` is the Keeper, whose children are the Terminals'
    /// programs and the Core.
    fn keeper(&self, pid: Pid) -> bool;
    /// Whether `pid` is a Keeper of Moonship other than that one: of any
    /// runtime folder (`is_keeper`).
    fn other_keeper(&self, pid: Pid) -> bool;
    /// Whether `pid` is the Core that asks.
    fn core(&self, pid: Pid) -> bool;
    /// Its parent, where it can be read.
    fn parent(&self, pid: Pid) -> Option<Pid>;
    /// The names it goes by: its process's and its program file's.
    fn names(&self, pid: Pid) -> Vec<String>;
    /// Its session, where it can be read.
    fn session(&self, pid: Pid) -> Option<Pid>;
    /// The live Terminal whose session it is in, as `( … & )`, `nohup` and
    /// `disown` keep it.
    fn of_session(&self, pid: Pid) -> Option<u32>;
    /// Whether `session` is one a Terminal began whose program ended: still
    /// that Terminal's, where no process took its number.
    fn ended(&self, session: Pid) -> bool;
    /// The Terminal it works for otherwise: the one opening now, for a
    /// program the Keeper started that no Terminal is known by yet
    /// (`opening`); or the one showing the conversation a server of
    /// Codex's runs it for.
    fn borrowed(&self, pid: Pid, opening: bool) -> Option<u32>;
    /// Whom the Core that asks began its child `pid` for, where that is the
    /// far end of a Bridge (ADR-0067): the process that asked for it, or none
    /// where that one is gone.
    fn begun_for(&self, _pid: Pid) -> Option<Option<Pid>> {
        None
    }
}

/// Who process `pid` is, as `seen` tells: a program in a Terminal, by its
/// parents or its session, or run for a conversation of one; a program
/// inside tmux or screen, wherever that server began; a person where none
/// of these is so; and a program where Moonship cannot see. The far end of a
/// Bridge that the Core began, and what runs below it, is whoever asked for
/// it, as that one is now.
pub(crate) fn judge(pid: Option<u32>, seen: &impl Seen) -> Who {
    let Some(mut pid) = pid.and_then(|pid| Pid::try_from(pid).ok()).filter(|pid| *pid > 1) else { return Who::Unseen };
    let mut at = pid;
    let mut opening = false;
    let mut steps = 0;
    // Up to launchd or init, through root's processes too, as `login` and
    // `sshd` are: a Terminal of this Core on the way is its.
    while at > 1 {
        steps += 1;
        // More than any real way up: a loop, or a way made to hide.
        if steps > 64 {
            return Who::Unseen;
        }
        if let Some(terminal) = seen.terminal(at) {
            return Who::Program(Some(terminal));
        }
        if seen.names(at).iter().any(|name| multiplexer(name)) {
            return Who::Multiplexed;
        }
        let parent = seen.parent(at);
        if parent.is_some_and(|parent| seen.core(parent))
            && let Some(asker) = seen.begun_for(at)
        {
            let Some(asker) = asker.filter(|asker| *asker > 1) else { return Who::Unseen };
            (pid, at) = (asker, asker);
            continue;
        }
        match parent {
            // A Terminal's program the Keeper started a moment ago.
            Some(parent) if seen.keeper(parent) && !seen.core(at) => {
                opening = true;
                break;
            }
            // Below another Keeper, in a session not its own: a program
            // of one of its Terminals, which began sessions of their own.
            // Its Core, in the Keeper's session, goes on up.
            Some(parent) if seen.other_keeper(parent) && (seen.session(at).is_none() || seen.session(at) != seen.session(parent)) => {
                return Who::Program(None);
            }
            Some(parent) => at = parent,
            // Not even its own process reads: not one of a person's.
            None if at == pid => return Who::Unseen,
            // A parent that cannot be read, as root's `sshd` is to a Bridge
            // where `/proc` hides others' processes: told by its session
            // below.
            None => break,
        }
    }
    if opening {
        return Who::Program(seen.borrowed(pid, true));
    }
    let Some(session) = seen.session(pid) else { return Who::Unseen };
    if let Some(terminal) = seen.of_session(pid) {
        return Who::Program(Some(terminal));
    }
    // Or one another Keeper's Terminal began, whose program is that Keeper's
    // child: an orphan of it is below no Keeper any more.
    if seen.ended(session) || seen.parent(session).is_some_and(|parent| seen.other_keeper(parent)) {
        return Who::Program(None);
    }
    match seen.borrowed(pid, false) {
        Some(terminal) => Who::Program(Some(terminal)),
        None => Who::Person,
    }
}

/// Whether a process or program of this name serves terminals of its own:
/// tmux, tmate, screen, zellij, dtach, abduco or WezTerm's mux server, by
/// any version or title, as `tmux: server`, `SCREEN` or `screen-5.0.1` are.
fn multiplexer(name: &str) -> bool {
    let name = name.rsplit('/').next().unwrap_or(name);
    let name = name.split([' ', ':']).next().unwrap_or(name).to_ascii_lowercase();
    // A version after a dash, as Homebrew names screen's program.
    let name = match name.split_once('-') {
        Some((base, version)) if version.starts_with(|c: char| c.is_ascii_digit()) => base,
        _ => &name,
    };
    matches!(name, "tmux" | "tmate" | "screen" | "zellij" | "dtach" | "abduco" | "wezterm-mux-server")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up computer: each process's parent (none where it cannot be
    /// read), name, session and terminal; the Terminals' programs and their
    /// terminals; the Keeper and the Core.
    #[derive(Clone)]
    struct Made {
        processes: Vec<(Pid, Option<Pid>, &'static str, Pid, u64)>,
        terminals: Vec<(u32, Pid, u64)>,
        keeper: Pid,
        core: Pid,
    }

    /// The same, with the far ends of Bridges its Core began, each with the
    /// process that asked for it.
    struct Begun(Made, Vec<(Pid, Option<Pid>)>);

    impl Seen for Begun {
        fn terminal(&self, pid: Pid) -> Option<u32> {
            self.0.terminal(pid)
        }
        fn keeper(&self, pid: Pid) -> bool {
            self.0.keeper(pid)
        }
        fn other_keeper(&self, pid: Pid) -> bool {
            self.0.other_keeper(pid)
        }
        fn core(&self, pid: Pid) -> bool {
            self.0.core(pid)
        }
        fn parent(&self, pid: Pid) -> Option<Pid> {
            self.0.parent(pid)
        }
        fn names(&self, pid: Pid) -> Vec<String> {
            self.0.names(pid)
        }
        fn session(&self, pid: Pid) -> Option<Pid> {
            self.0.session(pid)
        }
        fn of_session(&self, pid: Pid) -> Option<u32> {
            self.0.of_session(pid)
        }
        fn ended(&self, session: Pid) -> bool {
            self.0.ended(session)
        }
        fn borrowed(&self, pid: Pid, opening: bool) -> Option<u32> {
            self.0.borrowed(pid, opening)
        }
        fn begun_for(&self, pid: Pid) -> Option<Option<Pid>> {
            self.1.iter().find(|(far, _)| *far == pid).map(|(_, asker)| *asker)
        }
    }

    impl Made {
        fn of(&self, pid: Pid) -> Option<&(Pid, Option<Pid>, &'static str, Pid, u64)> {
            self.processes.iter().find(|p| p.0 == pid)
        }
    }

    impl Seen for Made {
        fn terminal(&self, pid: Pid) -> Option<u32> {
            self.terminals.iter().find(|t| t.1 == pid).map(|t| t.0)
        }
        fn keeper(&self, pid: Pid) -> bool {
            pid == self.keeper
        }
        fn other_keeper(&self, pid: Pid) -> bool {
            pid != self.keeper && self.of(pid).is_some_and(|p| p.2 == "moonship keeper")
        }
        fn core(&self, pid: Pid) -> bool {
            pid == self.core
        }
        fn parent(&self, pid: Pid) -> Option<Pid> {
            self.of(pid)?.1
        }
        fn names(&self, pid: Pid) -> Vec<String> {
            self.of(pid).map(|p| vec![p.2.to_owned()]).unwrap_or_default()
        }
        fn session(&self, pid: Pid) -> Option<Pid> {
            self.of(pid).map(|p| p.3)
        }
        fn of_session(&self, pid: Pid) -> Option<u32> {
            let (_, _, _, session, _) = *self.of(pid)?;
            self.terminals.iter().find(|t| t.1 == session).map(|t| t.0)
        }
        fn ended(&self, _: Pid) -> bool {
            false
        }
        fn borrowed(&self, _: Pid, _: bool) -> Option<u32> {
            None
        }
    }

    #[test]
    fn who_asked_is_told_by_the_way_up_and_the_session_and_unseen_is_a_program() {
        // Terminal 3's shell is 500, on terminal 77; the Keeper is 50,
        // the Core 60.
        let made = |processes: Vec<(Pid, Option<Pid>, &'static str, Pid, u64)>| Made { processes, terminals: vec![(3, 500, 77)], keeper: 50, core: 60 };
        let base = [(500, Some(50), "zsh", 500, 77), (50, Some(1), "moonship", 50, 0), (60, Some(50), "moonship", 60, 0)];
        let with = |more: &[(Pid, Option<Pid>, &'static str, Pid, u64)]| made([&base[..], more].concat());
        // A Terminal's direct child.
        assert_eq!(judge(Some(900), &with(&[(900, Some(500), "moonship", 500, 77)])), Who::Program(Some(3)));
        // An orphan that kept the Terminal's pty, as `( … & )`, `nohup`
        // and `disown` leave one: its parent is launchd.
        assert_eq!(judge(Some(900), &with(&[(900, Some(1), "moonship", 500, 77)])), Who::Program(Some(3)));
        // In a container, whose own terminals are counted from 0 again, on
        // one of the same number: its session tells that it is another.
        assert_eq!(judge(Some(900), &with(&[(900, Some(1), "moonship", 900, 77)])), Who::Person);
        // A shell inside tmux, whose server left the Terminal's session.
        let tmux = [(900, Some(800), "moonship", 800, 88), (800, Some(700), "zsh", 800, 88), (700, Some(1), "tmux: server", 700, 0)];
        assert_eq!(judge(Some(900), &with(&tmux)), Who::Multiplexed);
        // A parent that cannot be read, in the Terminal's session: its.
        let hidden = [(900, Some(800), "moonship", 500, 77), (800, None, "sudo", 500, 77)];
        assert_eq!(judge(Some(900), &with(&hidden)), Who::Program(Some(3)));
        // Its own process does not read: not seen.
        assert_eq!(judge(Some(900), &with(&[(900, None, "moonship", 900, 0)])), Who::Unseen);
        // No process at the other end: not seen.
        assert_eq!(judge(None, &with(&[])), Who::Unseen);
        // A way up longer than any real one.
        let long: Vec<_> = (1000..1070).map(|pid| (pid, Some(pid + 1), "sh", 1000, 0)).collect();
        assert_eq!(judge(Some(1000), &with(&long)), Who::Unseen);
        // A program the Keeper started that no Terminal knows yet.
        assert_eq!(judge(Some(900), &with(&[(900, Some(50), "claude", 900, 0)])), Who::Program(None));
        // The Core's own helpers are not Terminals'.
        assert_eq!(judge(Some(900), &with(&[(900, Some(60), "moonship", 60, 0)])), Who::Person);
        // The App: launchd's child, no terminal.
        assert_eq!(judge(Some(900), &with(&[(900, Some(1), "Moonship", 900, 0)])), Who::Person);
        // A Bridge under sshd, as a phone and another computer reach this
        // one: root's sshd may not read, its session and terminal are its own.
        let bridge = [(900, Some(800), "moonship", 800, 0), (800, Some(700), "sshd-session", 800, 0), (700, None, "sshd", 700, 0)];
        assert_eq!(judge(Some(900), &with(&bridge)), Who::Person);
        let readable = [(900, Some(800), "moonship", 800, 0), (800, Some(700), "sshd-session", 800, 0), (700, Some(1), "sshd", 700, 0)];
        assert_eq!(judge(Some(900), &with(&readable)), Who::Person);
        // A shell in another terminal program, through root's login.
        let elsewhere = [(900, Some(800), "moonship", 800, 99), (800, Some(300), "-zsh", 800, 99), (300, Some(200), "login", 300, 99), (200, Some(1), "Terminal", 200, 0)];
        assert_eq!(judge(Some(900), &with(&elsewhere)), Who::Person);
        // Below another Keeper, of a runtime folder a program named: its
        // Terminal began a session of its own, so it is a program, wherever
        // it asks; that Keeper's Core and what it starts are in its session.
        let other = [(400, Some(1), "moonship keeper", 400, 0), (410, Some(400), "moonship", 400, 0), (420, Some(400), "zsh", 420, 66)];
        assert_eq!(judge(Some(900), &with(&[&other[..], &[(900, Some(420), "moonship", 420, 66)]].concat())), Who::Program(None));
        assert_eq!(judge(Some(900), &with(&[&other[..], &[(900, Some(410), "moonship", 400, 0)]].concat())), Who::Person);
        assert_eq!(judge(Some(900), &with(&[&other[..], &[(900, Some(400), "sh", 900, 0)]].concat())), Who::Program(None));
        // An orphan of its Terminal too, by the session it kept; what that
        // Keeper's Core left behind is in the Keeper's.
        assert_eq!(judge(Some(900), &with(&[&other[..], &[(900, Some(1), "moonship", 420, 66)]].concat())), Who::Program(None));
        assert_eq!(judge(Some(900), &with(&[&other[..], &[(900, Some(1), "moonship", 400, 0)]].concat())), Who::Person);
    }

    /// The Core begins a far end for a person alone; this is the other wall:
    /// it is never more than whoever is at the other end of its connection.
    #[test]
    fn the_far_end_of_a_bridge_that_the_core_began_is_whoever_asked_for_it() {
        // Terminal 3's shell is 500; the Keeper is 50, the Core 60; the far
        // end 90 is the Core's child, `git` 91 below it, a hook 92 below that.
        let made = Made {
            processes: vec![
                (500, Some(50), "zsh", 500, 77), (50, Some(1), "moonship keeper", 50, 0), (60, Some(50), "moonship", 50, 0),
                (90, Some(60), "moonship", 50, 0), (91, Some(90), "git", 50, 0), (92, Some(91), "sh", 50, 0),
                // In the Terminal; an orphan of it; below sshd; inside tmux.
                (510, Some(500), "moonship", 500, 77), (511, Some(1), "perl", 500, 77),
                (520, Some(521), "moonship", 521, 0), (521, None, "sshd-session", 521, 0),
                (530, Some(531), "moonship", 531, 0), (531, Some(1), "tmux: server", 531, 0),
            ],
            terminals: vec![(3, 500, 77)],
            keeper: 50,
            core: 60,
        };
        let begun_for = |asker: Option<Pid>| Begun(made.clone(), vec![(90, asker)]);
        for pid in [90, 91, 92] {
            assert_eq!(judge(Some(pid), &begun_for(Some(510))), Who::Program(Some(3)), "{pid}");
            assert_eq!(judge(Some(pid), &begun_for(Some(511))), Who::Program(Some(3)), "{pid}");
            assert_eq!(judge(Some(pid), &begun_for(Some(530))), Who::Multiplexed, "{pid}");
            assert_eq!(judge(Some(pid), &begun_for(Some(520))), Who::Person, "{pid}");
            // One that ended, or whose number says nothing, is nobody's.
            for gone in [None, Some(0), Some(1), Some(599)] {
                assert_eq!(judge(Some(pid), &begun_for(gone)), Who::Unseen, "{pid} {gone:?}");
            }
        }
        // For what runs below another far end: as that one is.
        let two = |asker: Pid| {
            let mut made = made.clone();
            made.processes.extend([(80, Some(60), "moonship", 50, 0), (81, Some(80), "moonship", 50, 0)]);
            Begun(made, vec![(90, Some(81)), (80, Some(asker))])
        };
        assert_eq!((judge(Some(92), &two(510)), judge(Some(92), &two(520))), (Who::Program(Some(3)), Who::Person));
        // Round and round is no way up.
        assert_eq!(judge(Some(90), &begun_for(Some(91))), Who::Unseen);
        // What the Core began for itself is judged as ever.
        assert_eq!(judge(Some(90), &Begun(made.clone(), Vec::new())), Who::Person);
    }

    #[test]
    fn a_process_below_tmux_or_screen_is_a_program_wherever_that_server_began() {
        let made = |chain: &[(Pid, Option<Pid>, &'static str, Pid, u64)]| Made { processes: chain.to_vec(), terminals: vec![(3, 500, 77)], keeper: 50, core: 60 };
        // Run in the foreground of a Terminal: the server is met first.
        let below = [(900, Some(800), "moonship", 800, 88), (800, Some(700), "zsh", 800, 88), (700, Some(500), "/usr/bin/tmux", 500, 77), (500, Some(50), "zsh", 500, 77)];
        assert_eq!(judge(Some(900), &made(&below)), Who::Multiplexed);
        for server in ["SCREEN", "screen", "/opt/homebrew/Cellar/screen/5.0.1/bin/screen-5.0.1", "zellij", "dtach", "abduco", "tmux", "tmate", "/Applications/WezTerm.app/Contents/MacOS/wezterm-mux-server"] {
            let chain = [(900, Some(800), "moonship", 800, 0), (800, Some(700), "bash", 800, 0), (700, Some(1), server, 700, 0)];
            assert_eq!(judge(Some(900), &made(&chain)), Who::Multiplexed, "{server}");
        }
        // Names that only begin as one does are not one.
        for other in ["screencapture", "screen-recorder", "tmuxinator-helper", "zsh", "wezterm-gui", "wezterm"] {
            let chain = [(900, Some(800), "moonship", 800, 0), (800, Some(700), "bash", 800, 0), (700, Some(1), other, 700, 0)];
            assert_eq!(judge(Some(900), &made(&chain)), Who::Person, "{other}");
        }
    }

    #[test]
    fn a_programs_change_of_a_scheduled_task_or_an_issue_and_its_order_are_marked_as_one_and_only_a_person_takes_a_runs_turn() {
        let projects = |w: &[&str]| Request::Projects(crate::projects::Call(w.iter().map(|word| (*word).to_owned()).collect()));
        // A change goes on marked, after its last word, once.
        let add = projects(&["tasks", "add", "Nightly review", "--words", "Review the commits.", "--may", "ask"]);
        assert_eq!(for_program(&add, Who::Program(Some(3))), Ok(Some(projects(&["tasks", "add", "Nightly review", "--words", "Review the commits.", "--may", "ask", "--by-program"]))));
        for verb in ["edit", "run", "stop", "pause", "resume", "remove", "duplicate"] {
            assert_eq!(for_program(&projects(&["tasks", verb, "t1"]), Who::Unseen), Ok(Some(projects(&["tasks", verb, "t1", "--by-program"]))), "{verb}");
        }
        let marked = projects(&["tasks", "remove", "t1", "--by-program"]);
        assert_eq!(for_program(&marked, Who::Multiplexed), Ok(None));
        // An order for a project is anyone's, and says so where it goes.
        let order = projects(&["begin", "0123456789abcdef0123456789abcdef", r#"{"kind":"clone"}"#]);
        let marked = projects(&["begin", "0123456789abcdef0123456789abcdef", r#"{"kind":"clone"}"#, "--by-program"]);
        assert_eq!(for_program(&marked, Who::Unseen), Ok(None));
        assert_eq!(for_program(&order, Who::Program(Some(3))), Ok(Some(marked)));
        // What only reads goes on as it is.
        for read in [&["tasks", "list"][..], &["tasks", "show", "t1"], &["tasks", "history", "t1"], &["tasks", "when", "weekdays", "09:00"], &["tasks", "conversation", "claude", "c1"]] {
            assert_eq!(need(&projects(read)), Need::Anyone, "{read:?}");
        }
        // What shows on GitHub, or throws a draft away, goes on marked;
        // reading an issue is anyone's.
        for verb in ["new", "comment", "close", "reopen", "assign", "unassign", "label", "drop-draft", "assignee", "milestone", "edit"] {
            assert_eq!(for_program(&projects(&["issues", verb, "/p", "41"]), Who::Program(Some(3))), Ok(Some(projects(&["issues", verb, "/p", "41", "--by-program"]))), "{verb}");
        }
        assert_eq!(for_program(&projects(&["issues", "comment", "/p", "41", "Seen.", "--by-program"]), Who::Unseen), Ok(None));
        for read in [&["issues", "list", "/p"][..], &["issues", "view", "/p", "41"], &["issues", "drafts", "/p"], &["issues", "people", "/p"]] {
            assert_eq!(need(&projects(read)), Need::Anyone, "{read:?}");
        }
        // A pull request: what speaks for the person or cannot be taken
        // back is theirs; a comment, a reply and a line comment sent at once
        // go on marked; reading is anyone's (0.31).
        let pull = |rest: &[&str]| projects(&[&["pull-do", "w", "128"][..], rest].concat());
        for act in [&["review", "approve", "LGTM"][..], &["review", "request-changes", "No."], &["review", "comment", ""], &["merge", "squash", "abc"], &["auto", "squash", "abc"], &["auto-off"], &["queue", "abc"], &["unqueue"], &["update", "merge", "abc"], &["close"], &["reopen"], &["ready"], &["draft"], &["delete-comment", "IC_1"], &["edit-comment", "IC_1", "x"], &["edit", "T", "B"], &["delete-branch"], &["label", "L_1", "on"], &["request", "sam"], &["unrequest", "sam"], &["resolve", "T_1"], &["unresolve", "T_1"], &["rerun", "failed"], &["react", "IC_1", "HEART", "on"], &["viewed", "a.rs", "on"], &["line", "a.rs", "3", "right", "add", "x"], &["something-new", "x"], &["review", "approve", "LGTM", "--by-program"]] {
            assert_eq!(need(&pull(act)), Need::Person(PULL_PERSON), "{act:?}");
            assert!(for_program(&pull(act), Who::Program(Some(3))).is_err(), "{act:?}");
        }
        for act in [&["comment", "Seen."][..], &["reply", "PRRT_1", "Done."], &["line", "a.rs", "3", "right", "now", "Why?"]] {
            let mut marked = act.to_vec();
            marked.push("--by-program");
            assert_eq!(for_program(&pull(act), Who::Program(Some(3))), Ok(Some(pull(&marked))), "{act:?}");
            assert_eq!(for_program(&pull(&marked), Who::Unseen), Ok(None), "{act:?}");
        }
        for read in [&["pull-page", "w"][..], &["pull-page", "w", "128"], &["pull-more", "w", "128"], &["pull-diff", "w", "128"], &["pull-log", "w", "4711"], &["pull-ask", "w", "128", "checks"], &["pulls"], &["pr", "w"], &["pr-choices", "w"], &["issues", "pulls", "/p"]] {
            assert_eq!(need(&projects(read)), Need::Anyone, "{read:?}");
        }
        for person in [&["pull-watch", "w", "off"][..], &["pull-shown", "w", "IC_1"], &["pr", "w", "key", "ready", "Title", "Body"]] {
            assert!(matches!(need(&projects(person)), Need::Person(_)), "{person:?}");
        }
        // Who asks is told to anyone; a run's turn is a person's to take.
        assert_eq!(need(&projects(&["tasks-access"])), Need::Anyone);
        assert_eq!(need(&projects(&["tasks-take", "t1", "0123456789abcdef0123456789abcdef"])), Need::Person("take a scheduled task's turn"));
        assert!(for_program(&projects(&["tasks-take", "t1", "x"]), Who::Program(Some(3))).is_err());
    }

    #[test]
    fn the_table_tells_what_only_a_person_asks_and_marks_a_programs_change_of_actions() {
        let words = |words: &[&str]| words.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>();
        let projects = |w: &[&str]| Request::Projects(crate::projects::Call(words(w)));
        assert_eq!(need(&Request::List(words(&["archive", "ws"]))), Need::Person("archive a workspace"));
        assert_eq!(need(&Request::List(words(&["rows"]))), Need::Anyone);
        // Which phones hear of the agents here, every word of it.
        for asked in [&["alerts"][..], &["alerts", "add", "{}"], &["alerts", "change", "p", "{}"], &["alerts", "remove", "p"], &["alerts", "test", "p"], &["alerts", "later"]] {
            assert_eq!(need(&Request::List(words(asked))), Need::Person(crate::alerts::CANNOT), "{asked:?}");
            assert!(for_program(&Request::List(words(asked)), Who::Program(Some(3))).is_err());
        }
        assert!(for_program(&Request::List(words(&["used"])), Who::Program(Some(3))).is_err());
        assert_eq!(need(&Request::List(words(&["done", "3"]))), Need::Own("put away another Terminal's row"));
        assert_eq!(need(&Request::List(words(&["unseen", "3"]))), Need::Person("mark an answer unread"));
        for how in ["on", "off"] {
            assert_eq!(need(&Request::List(words(&["keep", "3", how]))), Need::Person("keep a row from being marked as Done"));
        }
        assert_eq!(need(&Request::List(words(&["cut", "leave"]))), Need::Person("leave what was cut off"));
        assert_eq!(need(&Request::List(words(&["chat", "3", "draft", "agents=2"]))), Need::Own("speak for the chat of another Terminal"));
        assert_eq!(need(&Request::Profiles { words: Vec::new() }), Need::Anyone);
        assert_eq!(need(&Request::Profiles { words: words(&["set", "claude", "name", "Work"]) }), Need::Person("change a profile"));
        assert_eq!(need(&Request::Profiles { words: words(&["always", "/p"]) }), Need::Anyone);
        assert_eq!(need(&Request::Profiles { words: words(&["sign-in", "claude@work"]) }), Need::Person("sign in to an account"));
        assert_eq!(need(&Request::Profiles { words: words(&["sign-in-over", "7"]) }), Need::Person("sign in to an account"));
        assert_eq!(need(&projects(&["settings", "/p"])), Need::Anyone);
        // Anyone puts an agent to sleep that loses nothing by it, and wakes one.
        for open in [&["sleep", "7,9"][..], &["wake", "7,9"], &["sleep-look", "7"], &["wake-now", "7"]] {
            assert_eq!(need(&projects(open)), Need::Anyone, "{open:?}");
        }
        for word in ["sleep", "sleep-look"] {
            assert_eq!(need(&projects(&[word, "7", "knowing", "typed,runs"])), Need::Person("put an agent to sleep that would lose something"));
        }
        for hard in [&["sleep-look", "7", "hard"][..], &["sleep-hard", "7", "{}"]] {
            assert_eq!(need(&projects(hard)), Need::Person("end an agent at work"), "{hard:?}");
        }
        assert_eq!(need(&projects(&["settings", "/p", "set", "a", "b"])), Need::Person("change a project's settings or read its variables"));
        // Also what the command that moves one asks of its Core.
        for word in ["relocate", "relocated"] {
            assert_eq!(need(&projects(&[word, "/p", "/q"])), Need::Person("move a project"));
        }
        // Anyone is told why the list does not read, and how to go on.
        assert_eq!((need(&projects(&["recover", "new"])), need(&projects(&["recover"]))), (Need::Person("put the list of projects aside"), Need::Anyone));
        // The word a list is asked with stands before the request and is
        // none of it: what follows is judged as it is without the word.
        for with in ["with-titles", "with-tasks", "with-temps"] {
            assert_eq!(need(&projects(&[with, "settings", "/p", "set", "a", "b"])), Need::Person("change a project's settings or read its variables"));
            assert_eq!(need(&projects(&[with, "list"])), Need::Anyone);
        }
        // Work without a project is anyone's to begin and to keep as one, as
        // a project is anyone's to add.
        assert_eq!(need(&projects(&["temp", "/p"])), Need::Anyone);
        assert_eq!(need(&projects(&["temp", "/p", "codex", "/bin/codex", "Fix it"])), Need::Anyone);
        assert_eq!(need(&projects(&["keep", "ws"])), Need::Anyone);
        assert_eq!(need(&projects(&["actions", "/p"])), Need::Anyone);
        assert_eq!(need(&projects(&["actions", "/p", "run", "Dev"])), Need::Anyone);
        assert_eq!(need(&projects(&["actions", "/p", "allow", "Dev"])), Need::Person(crate::projects::actions::CANNOT));
        // A program's own action goes on, marked as a program's.
        let add = projects(&["actions", "/p", "add", "Dev", "make", "--key", "1"]);
        assert_eq!(for_program(&add, Who::Program(Some(3))), Ok(Some(projects(&["actions", "/p", "by-program", "add", "Dev", "make", "--key", "1"]))));
        let marked = projects(&["actions", "/p", "by-program", "add", "Dev", "make"]);
        assert_eq!(for_program(&marked, Who::Unseen), Ok(None));
        // A person's word, refused to a program in the family's words.
        assert_eq!(
            for_program(&Request::List(words(&["archive", "ws"])), Who::Program(Some(3))),
            Err("Moonship cannot tell a person from a program inside a Terminal, so nothing there can archive a workspace. Use the App, or a shell outside Moonship.".into())
        );
        assert_eq!(Who::Unseen.refusal("archive a workspace"), "Moonship could not see who asked to archive a workspace, so it took this for a program. Use the App.");
        assert_eq!(Who::Older.refusal("archive a workspace"), OLDER);
        for who in [Who::Person, Who::Program(Some(3)), Who::Program(None), Who::Multiplexed, Who::Unseen, Who::Silent, Who::Older] {
            assert_eq!(Who::parse(&who.word()), who);
            // An older Core, or one that said nothing, is asked again.
            assert_eq!(who.lasting(), !matches!(who, Who::Silent | Who::Older));
        }
        assert_eq!(Who::parse("something new"), Who::Unseen);
        // A Core of 0.28 knows no such request; one that said nothing is
        // asked again; neither is a person.
        use crate::wire::Reply;
        assert_eq!(answered(Some(Reply::Failed { reason: "malformed request".into() })), Who::Older);
        assert_eq!(answered(Some(Reply::Failed { reason: "anything else".into() })), Who::Unseen);
        assert_eq!(answered(Some(Reply::Text { text: "terminal 4".into() })), Who::Program(Some(4)));
        assert_eq!(answered(None), Who::Silent);
        // The judgement of 0.28 is asked of a Core of 0.28's answer alone:
        // with any other the Core's answer stands, and it is never asked.
        for told in [Who::Person, Who::Program(Some(3)), Who::Program(None), Who::Multiplexed, Who::Unseen, Who::Silent] {
            assert_eq!(or_judged(told, || unreachable!("asked of {told:?}")), told);
        }
        assert_eq!(or_judged(Who::Older, || Who::Person), Who::Person);
        assert_eq!(or_judged(Who::Older, || Who::Older), Who::Older);
        // One it cannot place stays a Core of 0.28's.
        assert_eq!(judgement_of_0_28(None), Who::Older);
        // Every request the table can name is held by the Bridge to be read:
        // each kind `read` takes, as it goes on the wire.
        let kinds = [
            Request::List(words(&["archive", "ws"])),
            Request::Profiles { words: words(&["set", "claude"]) },
            projects(&["settings", "/p", "name", "x"]),
            Request::Consult(crate::consult::Call::Start { question: Default::default(), env: Vec::new() }),
            Request::LegacyConsult(crate::consult::Call::Start { question: Default::default(), env: Vec::new() }),
            Request::Consult(crate::consult::Call::InChat { terminal: 2, call: Box::new(crate::consult::Call::Say { task: true, text: "x".into(), key: "k".into() }) }),
            Request::AgentTab(crate::launch::Tab { parent: 5, folder: "/p".into(), agent: crate::agents::Agent::Claude, options: crate::launch::Options { browser: false, questions: false, review: false }, key: "ab".repeat(16) }),
            Request::Gate { id: 7, pid: 4242, shut: true },
            Request::Shows { id: 7, pid: 4242, session: "0194".into(), folder: "/p".into() },
            Request::FarEnd { told: Vec::new() },
            Request::Setup(words(&["yes"])),
            Request::Network(words(&["through", &"ab".repeat(16), "studio"])),
            Request::Browser { words: words(&["window", "4f", "9c", "MacBook", "over"]), payload: Vec::new() },
            Request::Preview { service: crate::bridge::preview::REACH },
        ];
        for request in kinds {
            let tag = request.encode()[4];
            assert!(gated(tag) && read(&request).is_some(), "{tag}");
        }
        for line in TABLE {
            assert!(gated(line.tag));
        }
    }

    #[test]
    fn an_agent_changes_no_server_and_reads_no_value() {
        let asks = |words: &[&str]| Request::Profiles { words: words.iter().map(|word| (*word).to_owned()).collect() };
        // The list itself has no value in it, nor has where it is.
        for words in [&["mcp", "list"][..], &["mcp-place"]] {
            assert_eq!(for_program(&asks(words), Who::Program(Some(3))), Ok(None), "{words:?}");
        }
        // Whatever starts a server, changes one, or tells what it is given,
        // also of a word that a later Moonship knows.
        for words in [
            &["mcp-access"][..], &["mcp"], &["mcp", "list", "more"], &["mcp", "entry", "linear"], &["mcp", "value", "linear", "Authorization"], &["mcp", "add", "{}"], &["mcp", "set", "linear", "1", "{}"],
            &["mcp", "remove", "linear"], &["mcp", "use", "linear", "codex", "on"], &["mcp", "allow", "codex", "yes"], &["mcp", "take", "claude", "linear"], &["mcp", "try", "linear"],
            &["mcp", "signin", "linear", "claude"], &["mcp", "signed", "linear", "claude"], &["mcp", "finish", "1", "x"], &["mcp", "later"],
        ] {
            for who in [Who::Program(Some(3)), Who::Program(None), Who::Multiplexed, Who::Unseen] {
                assert!(for_program(&asks(words), who).is_err_and(|why| why.contains("change your MCP servers")), "{words:?}");
            }
        }
    }

    /// An agent reads which profiles the browser has, and lets nobody in.
    #[test]
    fn an_agent_changes_no_profile_of_the_browser() {
        let asks = |words: &[&str]| Request::Profiles { words: words.iter().map(|word| (*word).to_owned()).collect() };
        assert_eq!(for_program(&asks(&["browser", "list"]), Who::Program(Some(3))), Ok(None));
        for words in [&["browser"][..], &["browser", "add", "Work"], &["browser", "agents", "default", "but"], &["browser", "opens", "codex", "p1"], &["browser", "remove", "p1"], &["browser", "later"]] {
            for who in [Who::Program(Some(3)), Who::Program(None), Who::Multiplexed, Who::Unseen] {
                assert!(for_program(&asks(words), who).is_err_and(|why| why.contains("change the browser's profiles")), "{words:?}");
            }
        }
    }

    // An agent asks how agents are set up here, and says yes for nobody.
    #[test]
    fn a_program_says_no_yes_to_setting_up_agents() {
        let asks = |words: &[&str]| Request::Setup(words.iter().map(|word| (*word).to_owned()).collect());
        for words in [&["status"][..], &["look"]] {
            assert_eq!(for_program(&asks(words), Who::Program(Some(3))), Ok(None), "{words:?}");
        }
        for words in [&["yes"][..], &["yes", "later"], &["no"], &["joins"], &["away"], &["put", "claude@work"], &["keep", "/home/ada/.claude/skills/moonship/SKILL.md"], &["use", "/home/ada/x"], &["others", "all"], &["others", "yes", "studio"], &["status", "now"], &["later"], &[]] {
            for who in [Who::Program(Some(3)), Who::Program(None), Who::Multiplexed, Who::Unseen] {
                let judged = for_program(&asks(words), who);
                // Words that ask for nothing are the Core's to refuse.
                assert!(words.is_empty() && judged == Ok(None) || judged == Err(who.refusal(SET_UP)), "{words:?} {who:?}: {judged:?}");
            }
        }
        assert!(gated(Request::SETUP_TAG));
    }

    /// An agent asks for a page with its own words alone: it neither says that
    /// it is a window, nor goes where a page of another computer goes.
    #[test]
    fn a_program_shows_no_page_and_goes_nowhere_from_another_computer() {
        let browser = |w: &[&str]| Request::Browser { words: w.iter().map(|word| (*word).to_owned()).collect(), payload: Vec::new() };
        assert_eq!(for_program(&browser(&["do", "3", "open", "http://localhost:3000/"]), Who::Program(Some(3))), Ok(None));
        for request in [browser(&["window", "4f", "9c", "MacBook", "over"]), browser(&["page", "1", "0"]), browser(&["claim", "3", "0"]), browser(&["take", "1"]), browser(&["answer", "1", "0"]), browser(&["carries", "1"]), browser(&[]), Request::Preview { service: crate::bridge::preview::REACH }] {
            for who in [Who::Program(Some(3)), Who::Program(None), Who::Multiplexed, Who::Unseen] {
                assert!(for_program(&request, who).is_err(), "{request:?}");
            }
            assert!(gated(request.encode()[4]));
        }
        // A server of the person's work is anyone's to look at, as before.
        assert_eq!(for_program(&Request::Preview { service: [7; 16] }, Who::Program(Some(3))), Ok(None));
    }

    // A program in a Terminal hears with no model and downloads none, over
    // a bridge as here: only a person, from the window or a phone, does.
    #[test]
    fn a_program_is_refused_every_word_of_talking_heard_elsewhere() {
        let voice = |w: &[&str], payload: &[u8]| Request::Voice { words: w.iter().map(|word| (*word).to_owned()).collect(), payload: payload.to_vec() };
        for request in [voice(&["key", "set", "openai"], b"sk-program"), voice(&["key", "remove", "openai"], b""), voice(&["hear", "openai", "gpt-transcribe", "en"], b"RIFF"), voice(&["offers"], b""), voice(&["models", "openai"], b""), voice(&[], b"")] {
            assert_eq!(need(&request), Need::Person(crate::hearing::CANNOT));
            let refused = for_program(&request, Who::Program(Some(3))).unwrap_err();
            assert_eq!(refused, format!("Moonship cannot tell a person from a program inside a Terminal, so nothing there can {}. Use the App, or a shell outside Moonship.", crate::hearing::CANNOT));
        }
        // Held whole on the way to another computer, to be read there first.
        assert!(gated(Request::VOICE_TAG));
    }

    /// Nothing a person types goes in while a Terminal's gate is shut: no
    /// program in a Terminal shuts one, nor opens one.
    #[test]
    fn a_program_is_refused_the_gate_of_a_terminal() {
        for shut in [true, false] {
            let request = Request::Gate { id: 7, pid: 4242, shut };
            let refused = for_program(&request, Who::Program(Some(3))).unwrap_err();
            assert_eq!(refused, "Moonship cannot tell a person from a program inside a Terminal, so nothing there can hold back what is typed in a Terminal. Use the App, or a shell outside Moonship.");
        }
    }

    #[test]
    fn a_program_is_refused_every_hearing_request() {
        let hear = |w: &[&str]| Request::Hear(w.iter().map(|word| (*word).to_owned()).collect());
        for request in [hear(&["models"]), hear(&["download", "large-v3"]), hear(&["listen", "tiny", "auto", "0"]), hear(&[]), Request::HearSound(vec![0; 4])] {
            assert_eq!(need(&request), Need::Person(crate::hear::CANNOT));
            let refused = for_program(&request, Who::Program(Some(3))).unwrap_err();
            assert_eq!(refused, "Moonship cannot tell a person from a program inside a Terminal, so nothing there can hear speech with a model or download one. Use the App, or a shell outside Moonship.");
            assert!(gated(Request::HEAR_TAG) && gated(Request::HEAR_SOUND_TAG));
        }
    }
}

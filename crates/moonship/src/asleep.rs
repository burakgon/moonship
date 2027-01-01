//! Agents asleep. A press ends the program of a quiet agent, and its tab,
//! its last screen and its conversation are kept; Return there, or a
//! message, starts it again in the same conversation. Here is what every
//! part of Moonship says of one: how it stands, the words for it, and what
//! would be lost. The way from the press to the Core is walked by whoever
//! asks, on the agent's own computer: what may take a while is never done
//! on the Core's loop.
mod given;
pub mod line;
mod put;

use crate::agents::Agent;
use crate::app::page::names_that;
use crate::chat::js::J;
use crate::projects;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How an agent stands with sleep, as `wire::Facts::sleep` tells it. Nothing
/// is told of what has no such thing: a shell, a chat, a Helper, an agent
/// that opens no conversation again.
pub const CAN: u32 = 1;
/// Asleep: `wire::Facts::sleep_says` is what it said last.
pub const ASLEEP: u32 = 2;
pub const WAKING: u32 = 3;
/// It did not wake, and sleeps on: `sleep_says` is why.
pub const NOT_WOKEN: u32 = 4;
/// Awake, and not to be put to sleep as it is: `sleep_says` is why, one of
/// the reasons below.
pub const NOT_NOW: u32 = 5;

/// The Status a `wire::Reply::Talk` tells of a sleeper, whose process is 0:
/// asleep, waking, or "error" as of any agent where it did not wake.
pub const TALK_ASLEEP: &str = "asleep";
pub const TALK_WAKING: &str = "waking";
pub const TALK_NOT_WOKEN: &str = "error";

/// Why one is not to be put to sleep now, where that passes: in two words or
/// three, which stand at the end of its row in a menu.
pub const WORKING: &str = "Working";
pub const ASKS: &str = "Asks You";
pub const STOPPED: &str = "Stopped";
pub const LATER: &str = "Goes On Later";
pub const HELPER: &str = "Has a Helper";

/// Why one is not, where that lasts: a sentence, which stands under its row.
pub const NOTHING_SAID: &str = "It has no conversation yet.";
pub const NO_WAY_BACK: &str = "It did not say how to open its conversation again.";
/// Of a Claude Code that shows its list of those in the background, or one
/// of them: ended here, that goes on there.
pub const IN_BACKGROUND: &str = "Its conversation goes on in the background.";
/// Of one whose program is none of its Terminal's: ended there, the agent
/// runs on.
pub const KEPT_OPEN: &str = "It runs in a program that keeps it open, such as tmux.";
pub const OWN_OPTIONS: &str = "It was started with options that Moonship cannot give it again.";
pub const FOLDER_GONE: &str = "Its folder is no longer there.";
pub const A_CHAT: &str = "Shown as a chat, it rests by itself.";

/// The same of a Terminal where there is no such thing: a shell, a chat, a
/// Helper, or an agent that opens no conversation again.
pub const NOT_ONE: &str = "There is no agent in it that can sleep.";

/// Why one stays awake, as a sentence: a row of a menu has two words for it.
pub fn why_awake(why: &str) -> &str {
    match why {
        WORKING => "It is working.",
        ASKS => "It asks you something.",
        STOPPED => "It is stopped with Ctrl-Z.",
        LATER => "It goes on by itself later.",
        HELPER => "It has a Helper.",
        ON_ITS_WAY => "It is waking.",
        why => why,
    }
}

/// What a size of memory is as a person reads it, by 1024 as the system
/// counts it: 640 MB, 1.8 GB. None of so little that it is not worth a word.
pub fn memory(bytes: u64) -> Option<String> {
    let mb = bytes as f64 / f64::from(1 << 20);
    let tens = (mb / 10.).round() * 10.;
    if mb < 50. {
        return None;
    }
    if tens < 1000. {
        return Some(format!("{tens:.0} MB"));
    }
    let gb = format!("{:.1}", mb / 1024.);
    Some(format!("{} GB", gb.strip_suffix(".0").unwrap_or(&gb)))
}

/// Whether a reason passes by itself, and so stands at the end of the row.
pub fn passes(why: &str) -> bool {
    !why.ends_with('.')
}

/// Why one that was to be put to sleep stays awake after all.
pub const BEGAN: &str = "It has begun to work.";
pub const NO_ROOM: &str = "There is no room to keep its screen. It stays awake.";
pub const NO_TIME: &str = "There was no time left for it. It stays awake.";

/// Why one did not wake, beside `FOLDER_GONE` and what it said itself as it
/// ended.
pub const CONVERSATION_GONE: &str = "Its conversation is gone.";
pub const PROFILE_GONE: &str = "Its profile was removed.";
pub const SILENT: &str = "It said nothing for a minute.";
/// The same, where the person's login shell did not answer, which says in
/// which account it wakes.
pub const SHELL_SILENT: &str = "Your login shell did not answer in time.";
/// The same, of one that ended without a word.
pub const ENDED: &str = "It ended without a word.";
/// The same, of a conversation another program has now: two would tangle it.
pub const ELSEWHERE: &str = "Its conversation is open outside Moonship.";

/// The same, where the conversation is open in Terminal `id`.
pub fn open_in(id: u32) -> String {
    format!("Its conversation is open in Terminal {id}.")
}

/// The same, of a program that is not there any more: `agent` by the name a
/// person knows it by.
pub fn not_installed(agent: &str) -> String {
    format!("{agent} is not installed any more.")
}

/// What is told of a sleeper as its message, which a window or a phone of
/// before shows as what the agent said last.
pub const PRESS_RETURN: &str = "Asleep · Press Return to wake it";
/// The same while it wakes, which is why it is not put to sleep then, too;
/// and where it did not.
pub const ON_ITS_WAY: &str = "Waking…";

pub fn not_woken(why: &str) -> String {
    format!("It did not wake: {why}")
}

/// What its chat says where its conversation could not be kept.
pub const NOT_KEPT: &str = "Its conversation shows again once it is awake.";

/// What is said to who types into a sleeper from a command.
pub fn refusal(agent: &str, id: u32) -> String {
    format!("{agent} in Terminal {id} is asleep: moonship wake {id}.")
}

/// What would be lost if an agent were put to sleep: named to the person
/// before, one line for each.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lost {
    /// Words at its prompt, not sent.
    Typed,
    /// Programs it started, or its shell, that still run: their names, or
    /// how many where nobody can tell more.
    Runs { names: Vec<String>, count: usize },
    /// A loop that sets its own pace.
    Loop,
    /// Tasks for set times: those it sleeps through do not come.
    Later,
    /// Words it was started with that it cannot be given again.
    Words(Vec<String>),
    /// Its screen is not known: nobody can tell whether words stand there.
    Unseen,
    /// Its screen says nothing of its model, its effort or its mode, which it
    /// forgets.
    Mode,
}

impl Lost {
    /// Every kind, as the words after `knowing` name them.
    pub const KINDS: [&str; 7] = ["typed", "runs", "loop", "later", "words", "unseen", "mode"];

    pub fn kind(&self) -> &'static str {
        match self {
            Lost::Typed => "typed",
            Lost::Runs { .. } => "runs",
            Lost::Loop => "loop",
            Lost::Later => "later",
            Lost::Words(_) => "words",
            Lost::Unseen => "unseen",
            Lost::Mode => "mode",
        }
    }

    /// The line of the question that says so, of the agent called `name`.
    pub fn line(&self, name: &str) -> String {
        match self {
            Lost::Typed => format!("What you typed in “{name}” and did not send is lost."),
            Lost::Runs { names, count } => names_that(names, "is still running, and ends.", "are still running, and end.").unwrap_or_else(|| match count {
                0 | 1 => "A command it started is still running, and ends.".into(),
                many => format!("{many} commands it started are still running, and end."),
            }),
            Lost::Loop => "Its loop ends. Type /loop again once it is awake.".into(),
            Lost::Later => "Its task for later does not run while it sleeps.".into(),
            Lost::Words(words) => format!("It comes back without “{}”, which it was started with.", words.join(" ")),
            Lost::Unseen => "Moonship cannot see whether something is typed there and not sent.".into(),
            Lost::Mode => "Moonship cannot see how it is set now. It comes back as it was started, and asks before it acts.".into(),
        }
    }

    fn json(&self) -> J {
        let names = match self {
            Lost::Runs { names, .. } | Lost::Words(names) => names.iter().map(J::from).collect(),
            Lost::Typed | Lost::Loop | Lost::Later | Lost::Unseen | Lost::Mode => Vec::new(),
        };
        let told = J::obj().with("kind", self.kind()).with("names", names);
        if let Lost::Runs { count, .. } = self { told.with("count", *count) } else { told }
    }

    /// None for a kind this version does not know, which it cannot name
    /// either.
    fn read(told: &J) -> Option<Lost> {
        let names = || told.arr("names").iter().filter_map(|name| name.as_str().map(str::to_owned)).collect::<Vec<_>>();
        Some(match told.str("kind")? {
            "typed" => Lost::Typed,
            "runs" => Lost::Runs { names: names(), count: told.num("count").unwrap_or_default() as usize },
            "loop" => Lost::Loop,
            "later" => Lost::Later,
            "words" => Lost::Words(names()),
            "unseen" => Lost::Unseen,
            "mode" => Lost::Mode,
            _ => return None,
        })
    }
}

/// What came of `sleep`: which agents sleep now, which would lose something
/// that the person was not told of, and which stay awake.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Told {
    /// With how many bytes of memory its programs held.
    pub slept: Vec<(u32, u64)>,
    pub asks: Vec<(u32, Vec<Lost>)>,
    /// With why: one of the reasons above.
    pub stays: Vec<(u32, String)>,
}

impl Told {
    pub fn json(&self) -> String {
        let of = |id: &u32| J::obj().with("id", u64::from(*id));
        J::obj()
            .with("slept", self.slept.iter().map(|(id, freed)| of(id).with("freed", *freed)).collect::<Vec<_>>())
            .with("asks", self.asks.iter().map(|(id, lost)| of(id).with("lost", lost.iter().map(Lost::json).collect::<Vec<_>>())).collect::<Vec<_>>())
            .with("stays", self.stays.iter().map(|(id, why)| of(id).with("why", why)).collect::<Vec<_>>())
            .text()
    }

    pub fn read(text: &str) -> Option<Told> {
        let told = J::parse(text)?;
        let id = |one: &J| one.num("id").map(|id| id as u32);
        Some(Told {
            slept: told.arr("slept").iter().filter_map(|one| Some((id(one)?, one.num("freed").unwrap_or_default() as u64))).collect(),
            asks: told.arr("asks").iter().filter_map(|one| Some((id(one)?, one.arr("lost").iter().filter_map(Lost::read).collect()))).collect(),
            stays: told.arr("stays").iter().filter_map(|one| Some((id(one)?, one.str("why")?.to_owned()))).collect(),
        })
    }
}

/// How long the answer to `sleep` may take, whichever agents it is asked for:
/// the conversation of each is kept first, which is read as a whole.
pub const TAKES: Duration = Duration::from_secs(150);

/// `sleep ID,ID… [knowing KIND,KIND…]`, `sleep quiet`, for all that are quiet
/// but the one looked at, and `wake ID,ID…`, of this computer's agents, for
/// who asks over `core`.
pub fn serve(core: &mut UnixStream, args: &[&str]) -> Result<String, String> {
    let ids = |list: &str| list.split(',').map(|id| id.parse().ok()).collect::<Option<Vec<u32>>>().ok_or("Name agents by their Terminals: 7,9.");
    match args {
        ["sleep", "quiet"] => Ok(put::quiet(core)?.json()),
        ["sleep", list] => Ok(put(core, &ids(list)?, &[]).json()),
        ["sleep", list, "knowing", kinds] => Ok(put(core, &ids(list)?, &kinds.split(',').collect::<Vec<_>>()).json()),
        ["wake", list] => Ok(J::obj().with("waking", wake(core, &ids(list)?).into_iter().map(|id| J::from(u64::from(id))).collect::<Vec<_>>()).text()),
        _ => Err("Use sleep ID,ID, sleep quiet or wake ID,ID.".into()),
    }
}

/// Puts agents to sleep, each that is quiet and would lose nothing but the
/// kinds of `knowing`, which the person was told of.
pub fn put(core: &mut UnixStream, ids: &[u32], knowing: &[&str]) -> Told {
    put::put(core, ids, knowing)
}

/// Ends the agent in Terminal `id` as it is, at work or not, for its person
/// whose Stop it did not hear, and wakes it at once in the same conversation.
/// An error is why it goes on as it is.
pub fn again(core: &mut UnixStream, id: u32) -> Result<(), String> {
    put::hard(core, id)?;
    wake(core, &[id]);
    Ok(())
}

/// What ends with the program of the agent in Terminal `id`, which started it
/// and left it running: by name, or how much of it where nobody can tell more.
pub fn ends(core: &mut UnixStream, id: u32) -> Vec<String> {
    match put::runs(core, id) {
        Some(Lost::Runs { names, .. }) if !names.is_empty() => names,
        Some(Lost::Runs { count: 0 | 1, .. }) => vec!["A command it started".into()],
        Some(Lost::Runs { count, .. }) => vec![format!("{count} commands it started")],
        _ => Vec::new(),
    }
}

/// Wakes agents, and tells which of them wake now or did already.
pub fn wake(core: &mut UnixStream, ids: &[u32]) -> Vec<u32> {
    ids.iter().copied().filter(|id| projects::access_with(core, &["wake-now", &id.to_string()]).is_ok()).collect()
}

/// The folder `agent` keeps its own in by the variables of its `home`, each
/// with a value or as one that is not there. None of one in whose folder
/// Moonship keeps nothing.
pub fn folder(agent: Agent, home: &[(&str, Option<&str>)]) -> Option<PathBuf> {
    let value = |name: &str| match home.iter().find(|(known, _)| *known == name) {
        Some((_, value)) => value.map(str::to_owned),
        None => std::env::var(name).ok(),
    };
    if agent == Agent::Antigravity {
        return Some(Path::new(&value("HOME")?).join(crate::antigravity::FOLDER));
    }
    let variables: Vec<(String, String)> = ["HOME", "CLAUDE_CONFIG_DIR", "CODEX_HOME", "PI_CODING_AGENT_DIR"].into_iter().filter_map(|name| Some((name.to_owned(), value(name)?))).collect();
    crate::profiles::kept_by(agent, &variables)
}

/// Whether `agent` keeps the conversation `session` where the variables of its
/// `home` say, and then whether a program has it. None where it is not found.
pub fn kept(agent: Agent, session: &str, home: &[(&str, Option<&str>)]) -> Option<bool> {
    let folder = folder(agent, home)?;
    let found = crate::conversations::kept_in(agent.chat_name(), &folder, session);
    match agent {
        Agent::Antigravity => found.filter(|_| crate::antigravity::keeps(&folder, session)),
        // It is found by its name, which Codex has in a file of its own. That
        // may lose one, and the conversation is there all the same.
        Agent::Codex => found.or_else(|| crate::codex::keeps(&folder, session).then_some(false)),
        _ => found,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_would_be_lost_is_named_in_a_line_for_each() {
        let runs = |names: &[&str], count| Lost::Runs { names: names.iter().map(|name| (*name).to_owned()).collect(), count }.line("Fix the login");
        assert_eq!(Lost::Typed.line("Fix the login"), "What you typed in “Fix the login” and did not send is lost.");
        assert_eq!(runs(&["npm"], 1), "npm is still running, and ends.");
        assert_eq!(runs(&["npm", "cargo"], 2), "npm and cargo are still running, and end.");
        assert_eq!(runs(&[], 1), "A command it started is still running, and ends.");
        assert_eq!(runs(&[], 2), "2 commands it started are still running, and end.");
        assert_eq!(Lost::Words(vec!["--beta".into(), "x".into()]).line(""), "It comes back without “--beta x”, which it was started with.");
        assert_eq!(Lost::Later.line(""), "Its task for later does not run while it sleeps.");
        assert_eq!(Lost::Mode.line(""), "Moonship cannot see how it is set now. It comes back as it was started, and asks before it acts.");
    }

    #[test]
    fn what_came_of_it_reads_as_it_was_told() {
        let told = Told {
            slept: vec![(7, 671_088_640)],
            asks: vec![(9, vec![Lost::Typed, Lost::Runs { names: vec!["npm".into()], count: 1 }, Lost::Runs { names: Vec::new(), count: 2 }, Lost::Loop, Lost::Later, Lost::Words(vec!["--beta".into()]), Lost::Unseen, Lost::Mode])],
            stays: vec![(11, WORKING.into())],
        };
        assert_eq!(Told::read(&told.json()), Some(told.clone()));
        assert!(told.asks[0].1.iter().all(|lost| Lost::KINDS.contains(&lost.kind())));
        assert_eq!(
            Told { asks: vec![(9, vec![Lost::Typed])], ..told }.json(),
            r#"{"slept":[{"id":7,"freed":671088640}],"asks":[{"id":9,"lost":[{"kind":"typed","names":[]}]}],"stays":[{"id":11,"why":"Working"}]}"#
        );
        // What a later version names that this one cannot is left out.
        assert_eq!(Told::read(r#"{"asks":[{"id":9,"lost":[{"kind":"moon","names":[]}]}]}"#), Some(Told { asks: vec![(9, Vec::new())], ..Told::default() }));
    }

    /// Looked for in the home it had, whatever this one is. What was typed to
    /// an Antigravity stays in its history once the conversation is gone. That
    /// of a Codex may have lost its name.
    #[test]
    fn a_conversation_that_is_gone_is_told_from_one_that_is_kept() {
        const ID: &str = "7b5e0f7c-1d2e-4c3b-9a8f-2f4f6f1c9e21";
        let home = std::env::temp_dir().join(format!("ms-asleep-kept-{}", std::process::id()));
        let own = home.join(crate::antigravity::FOLDER);
        std::fs::create_dir_all(own.join("conversations")).unwrap();
        std::fs::write(own.join("history.jsonl"), format!("{{\"display\":\"Fix the login\",\"timestamp\":3000,\"workspace\":\"/w/orbit\",\"conversationId\":\"{ID}\"}}\n")).unwrap();
        let there = |home: &Path| kept(Agent::Antigravity, ID, &[("HOME", home.to_str())]);
        assert_eq!(there(&home), None);
        std::fs::write(own.join(format!("conversations/{ID}.db")), "").unwrap();
        assert_eq!(there(&home), Some(false));
        assert_eq!(there(&home.join("other")), None);

        const NAMED: &str = "01a2a7e5-2b23-7a42-9124-667cf77800ad";
        let there = |home: &Path| kept(Agent::Codex, NAMED, &[("HOME", home.to_str()), ("CODEX_HOME", None)]);
        let day = home.join(".codex/sessions/2026/12/24");
        let (record, names) = (day.join(format!("rollout-2026-12-24T11-52-22-{NAMED}.jsonl")), home.join(".codex/session_index.jsonl"));
        std::fs::create_dir_all(&day).unwrap();
        std::fs::write(&names, format!("{{\"id\":\"{NAMED}\",\"thread_name\":\"Fix the login\",\"updated_at\":\"2026-12-24T11:52:25Z\"}}\n")).unwrap();
        assert_eq!(there(&home), None);
        std::fs::write(&record, "{\"type\":\"session_meta\",\"payload\":{\"cwd\":\"/w/orbit\"}}\n").unwrap();
        assert_eq!(there(&home), Some(false));
        std::fs::write(&names, "").unwrap();
        assert_eq!(there(&home), Some(false));
        assert_eq!(there(&home.join("other")), None);
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn memory_is_told_as_a_person_reads_it() {
        let told = [49 << 20, 50 << 20, 643 << 20, 994 << 20, 996 << 20, 2 << 30, (1 << 30) / 10 * 18].map(|bytes: u64| memory(bytes).unwrap_or_default());
        assert_eq!(told, ["", "50 MB", "640 MB", "990 MB", "1 GB", "2 GB", "1.8 GB"]);
    }

    #[test]
    fn a_reason_that_passes_is_told_from_one_that_lasts() {
        assert!([WORKING, ASKS, STOPPED, LATER, HELPER].iter().all(|why| passes(why)));
        assert!(![NOTHING_SAID, NO_WAY_BACK, IN_BACKGROUND, KEPT_OPEN, OWN_OPTIONS, FOLDER_GONE, A_CHAT].iter().any(|why| passes(why)));
    }
}

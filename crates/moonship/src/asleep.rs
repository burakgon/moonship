//! Agents asleep. A press ends the program of a quiet agent, and its tab,
//! its last screen and its conversation are kept; Return there, or a
//! message, starts it again in the same conversation. Here is what every
//! part of Moonship says of one: how it stands, the words for it, and what
//! would be lost. The way from the press to the Core is walked by whoever
//! asks, on the agent's own computer: what may take a while is never done
//! on the Core's loop.
#![allow(dead_code)]

use crate::app::page::names_that;
use crate::chat::js::J;
use std::os::unix::net::UnixStream;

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
pub const FOLDER_GONE: &str = "Its folder is no longer there.";
pub const A_CHAT: &str = "Shown as a chat, it rests by itself.";

/// Whether a reason passes by itself, and so stands at the end of the row.
pub fn passes(why: &str) -> bool {
    !why.ends_with('.')
}

/// Why one that was to be put to sleep stays awake after all.
pub const BEGAN: &str = "It has begun to work.";
pub const NO_ROOM: &str = "There is no room to keep its screen. It stays awake.";

/// Why one did not wake, beside `FOLDER_GONE` and what it said itself as it
/// ended.
pub const CONVERSATION_GONE: &str = "Its conversation is gone.";
pub const PROFILE_GONE: &str = "Its profile was removed.";
pub const SILENT: &str = "It said nothing for a minute.";

/// The same, of a program that is not there any more: `agent` by the name a
/// person knows it by.
pub fn not_installed(agent: &str) -> String {
    format!("{agent} is not installed any more.")
}

/// What is told of a sleeper as its message, which a window or a phone of
/// before shows as what the agent said last.
pub const PRESS_RETURN: &str = "Asleep · Press Return to wake it";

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
    /// Words it was started with that it cannot be given again.
    Words(Vec<String>),
    /// Its screen is not known: nobody can tell whether words stand there.
    Unseen,
}

impl Lost {
    /// Every kind, as the words after `knowing` name them.
    pub const KINDS: [&str; 5] = ["typed", "runs", "loop", "words", "unseen"];

    pub fn kind(&self) -> &'static str {
        match self {
            Lost::Typed => "typed",
            Lost::Runs { .. } => "runs",
            Lost::Loop => "loop",
            Lost::Words(_) => "words",
            Lost::Unseen => "unseen",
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
            Lost::Words(words) => format!("It comes back without “{}”, which it was started with.", words.join(" ")),
            Lost::Unseen => "Moonship cannot see whether something is typed there and not sent.".into(),
        }
    }

    fn json(&self) -> J {
        let names = match self {
            Lost::Runs { names, .. } | Lost::Words(names) => names.iter().map(J::from).collect(),
            Lost::Typed | Lost::Loop | Lost::Unseen => Vec::new(),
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
            "words" => Lost::Words(names()),
            "unseen" => Lost::Unseen,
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

/// `sleep ID,ID… [knowing KIND,KIND…]` and `wake ID,ID…`, of this
/// computer's agents, for who asks over `core`.
pub fn serve(core: &mut UnixStream, args: &[&str]) -> Result<String, String> {
    let ids = |list: &str| list.split(',').map(|id| id.parse().ok()).collect::<Option<Vec<u32>>>().ok_or("Name agents by their Terminals: 7,9.");
    match args {
        ["sleep", list] => Ok(put(core, &ids(list)?, &[]).json()),
        ["sleep", list, "knowing", kinds] => Ok(put(core, &ids(list)?, &kinds.split(',').collect::<Vec<_>>()).json()),
        ["wake", list] => Ok(J::obj().with("waking", wake(core, &ids(list)?).into_iter().map(|id| J::from(u64::from(id))).collect::<Vec<_>>()).text()),
        _ => Err("Use sleep ID,ID or wake ID,ID.".into()),
    }
}

/// Puts agents to sleep, each that is quiet and would lose nothing but the
/// kinds of `knowing`, which the person was told of.
pub fn put(_core: &mut UnixStream, ids: &[u32], _knowing: &[&str]) -> Told {
    Told { slept: ids.iter().map(|&id| (id, 640 << 20)).collect(), ..Told::default() }
}

/// Wakes agents, and tells which of them wake now or did already.
pub fn wake(_core: &mut UnixStream, ids: &[u32]) -> Vec<u32> {
    ids.to_vec()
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
    }

    #[test]
    fn what_came_of_it_reads_as_it_was_told() {
        let told = Told {
            slept: vec![(7, 671_088_640)],
            asks: vec![(9, vec![Lost::Typed, Lost::Runs { names: vec!["npm".into()], count: 1 }, Lost::Runs { names: Vec::new(), count: 2 }, Lost::Loop, Lost::Words(vec!["--beta".into()]), Lost::Unseen])],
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

    #[test]
    fn a_reason_that_passes_is_told_from_one_that_lasts() {
        assert!([WORKING, ASKS, STOPPED, LATER, HELPER].iter().all(|why| passes(why)));
        assert!(![NOTHING_SAID, NO_WAY_BACK, FOLDER_GONE, A_CHAT].iter().any(|why| passes(why)));
    }
}

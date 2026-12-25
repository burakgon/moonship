//! What the agent a chat runs in its own Terminal tells (0.29, parity).
//!
//! A chat put in its Terminal form runs its agent's own program there, in
//! front of the chat's program. That program tells how its conversation is
//! resumed as any agent in a Terminal does (OSC 7577, or Claude Code's hook
//! through `Report`), and tells it anew where the person begins another
//! there (`/clear`, `/new`) or takes another up. The Core never takes it for
//! an agent of the Terminal's own: the chat holds that conversation, and a
//! second follower, a row of its own or a second start of it would split
//! one conversation in two. So it is kept aside, in this Core's memory
//! alone (never in the layout, what is saved for a restore or what a
//! handoff passes on), by the program that told it, for the chat's own
//! program to ask once its agent's program is gone (`Held`).
//!
//! Which program is the chat's is what this Core started, never what a
//! report says: anything in front of the chat holds the Terminal's secret.
//! With that program's number, only how a chat opens again counts, and its
//! mark only while the chat has the terminal back.
//! What runs below an agent that told already (a `claude -p` its Bash tool
//! ran, with the same secret and hook) tells nothing of the chat's: it is
//! dropped, and of what is kept the nearest to the program the chat put in
//! front answers.
//! A Codex that is told to go without another project's variables tells
//! nothing of its conversation: the one its title names is kept for it.
use super::*;

/// How many programs of one Terminal are kept: the agent's own, and what it
/// ran that told before it did, of the return marked last and the one on.
const KEPT: usize = 8;

/// What the agent's own programs in one chat's Terminal told.
#[derive(Debug, Default)]
pub(super) struct Kept {
    told: Vec<Told>,
    /// The last mark the chat's own program told with: all its agent's
    /// program wrote in the Terminal before it was heard.
    mark: u64,
    /// The mark before it: what was told between the two is of the return
    /// the last one marked.
    before: u64,
}

/// What one program told last in one return: its command, or none where it
/// took that back.
#[derive(Debug)]
struct Told {
    pid: Pid,
    /// When it started: another given its number later is not it.
    started: u64,
    /// The programs between it and the chat's, each with when it started:
    /// a launcher that did not hand its number on to the agent, or the
    /// agent that ran it.
    above: Vec<(Pid, u64)>,
    /// The chat's mark heard last before it: the return it is of.
    after: u64,
    time: u64,
    argv: Option<Vec<String>>,
}

impl Core {
    /// A report heard in Terminal `id` that its chat's own program did not
    /// send, where the Terminal holds a chat whose program still runs:
    /// kept for the chat, and nothing else is done with it. Whether it was
    /// such. The chat's own report goes on as before, its mark kept where
    /// it has the terminal back; anything else told with its number goes.
    pub(super) fn held_report(&mut self, id: u32, heard: &resume::Heard, body: &[u8]) -> bool {
        let terminals = &self.terminals;
        self.held.retain(|terminal, _| terminals.contains_key(terminal));
        let Some(program) = self.chat_program(id) else { return false };
        if heard.pid == program {
            // It tells only how it opens again: anything else told with its
            // number is told by what runs in front of it.
            if !matches!(&heard.report, Some(resume::Report::Set { argv, .. }) if crate::chat::opened_by(argv).is_some()) {
                return true;
            }
            // And it marks only once it took the terminal back from that:
            // its group is its own, or the Terminal's first program's.
            let top = self.terminals.get(&id).map_or(0, |t| t.pid);
            let has_terminal = sys::process(program).is_some_and(|process| process.foreground == program || process.foreground == top);
            if let Some(mark) = resume::mark_of(body).filter(|_| has_terminal) {
                let kept = self.held.entry(id).or_default();
                if kept.mark != mark {
                    // What returns before the one it marks told is answered.
                    let marked = kept.mark;
                    kept.told.retain(|t| t.after == marked);
                    kept.before = std::mem::replace(&mut kept.mark, mark);
                }
            }
            return false;
        }
        // Anything else that tells there runs in front of it: its agent's
        // own program, or what that runs.
        let kept = self.held.entry(id).or_default();
        let after = kept.mark;
        let told = &mut kept.told;
        let mine = |t: &Told| t.after == after && t.pid == heard.pid;
        let (started, above) = match sys::process(heard.pid) {
            Some(process) => match above(heard.pid, program) {
                Some(above) => (process.started, above),
                // Not below the chat's program: no agent of its.
                None => return true,
            },
            // Gone by the time it was heard, as a program that takes back
            // what it told as it quits: what it told while it ran says
            // where it was.
            None => match told.iter().find(|t| mine(t)) {
                Some(before) => (before.started, before.above.clone()),
                None => return true,
            },
        };
        // What runs below a program that told already is not the chat's
        // agent: a `claude -p` the agent's Bash tool ran, a hook script.
        if above.iter().any(|&(pid, at)| told.iter().any(|t| t.after == after && t.pid == pid && t.started == at)) {
            return true;
        }
        if told.iter().any(|t| mine(t) && t.time > heard.time) {
            return true;
        }
        told.retain(|t| !mine(t));
        let argv = match &heard.report {
            Some(resume::Report::Set { argv, .. }) => Some(argv.clone()),
            // Taken back, or no good: it holds none it can name.
            Some(resume::Report::Clear) | None => None,
        };
        told.push(Told { pid: heard.pid, started, above, after, time: heard.time, argv });
        // The deepest goes first, the agent's own program last of all.
        while told.len() > KEPT {
            let deepest = told.iter().enumerate().max_by_key(|(at, t)| (t.above.len(), std::cmp::Reverse(*at))).map(|(at, _)| at);
            if let Some(at) = deepest {
                told.remove(at);
            }
        }
        true
    }

    /// Keeps what the Codex shows that a chat runs in Terminal `id`, whose
    /// first program is `top`, where Moonship's own words keep it from
    /// telling ([`codex::start`]): the conversation it was started with,
    /// until its title says another or none. The `others` are what other
    /// Terminals show. Whether a chat is there at all.
    pub(super) fn held_shown(&mut self, id: u32, top: Pid, others: &[String]) -> bool {
        let Some(program) = self.chat_program(id) else { return false };
        let front = Self::front_of(top).and_then(codex::in_front).map(|pid| (pid, sys::arguments(pid)));
        let Some((pid, words)) = front.filter(|(_, words)| codex::start::silenced(words)) else { return true };
        let (Some(process), Some(above)) = (sys::process(pid), above(pid, program)) else { return true };
        let (kept, shown) = (self.held.entry(id).or_default(), self.codexes.entry(id).or_default());
        let known = kept.told.iter().position(|t| t.after == kept.mark && t.pid == pid && t.started == process.started);
        if known.is_none()
            && let Some(at) = words.iter().position(|word| word == "resume")
            && let Some(session) = words.get(at + 1)
        {
            shown.opens(pid, session.clone(), String::new());
        }
        let shows = shown.opened().or_else(|| shown.look(pid, others).map(|(session, folder)| (pid, session, folder)));
        let argv = shows.map(|(_, session, _)| codex::resumed(&session));
        let told = Told { pid, started: process.started, above, after: kept.mark, time: seconds(), argv };
        match known {
            Some(at) => kept.told[at] = told,
            None => kept.told.push(told),
        }
        true
    }

    /// The chat's own program in Terminal `id`, as this Core started it:
    /// the Terminal's first program, or the one a restore's sh runs and
    /// waits for. Never as a report says, nor by the order of numbers.
    pub(super) fn chat_program(&self, id: u32) -> Option<Pid> {
        let top = self.terminals.get(&id).map(|t| t.pid).filter(|&pid| pid > 0)?;
        let chat = |pid: Pid| {
            let argv = sys::arguments(pid);
            matches!(argv.as_slice(), [exe, chat, how, ..] if chat == "chat" && matches!(how.as_str(), "--agent" | "--open") && Path::new(exe).file_name().is_some_and(|name| name == "moonship"))
        };
        if chat(top) {
            return Some(top);
        }
        let mut below: Vec<Pid> = sys::children(top).into_iter().filter(|&child| sys::process(child).is_some_and(|process| process.parent == top) && chat(child)).collect();
        below.sort_unstable();
        below.dedup();
        match below.as_slice() {
            [only] => Some(*only),
            _ => None,
        }
    }

    /// `Held`: what program `pid` in Terminal `id` told last in the return
    /// `mark` ends, or what ran first below it, for that Terminal's chat
    /// program alone; any other caller hears nothing, and nothing is
    /// changed by asking. Asked of no program: for how long nobody has typed
    /// there, as far back as this Core knows.
    pub(super) fn held_told(&self, client: RawFd, id: u32, pid: u32, mark: u64) -> Reply {
        let nothing = Reply::Text { text: String::new() };
        let caller = sys::peer_pid(client).and_then(|caller| Pid::try_from(caller).ok());
        if caller.is_none() || caller != self.chat_program(id) {
            return nothing;
        }
        if pid == 0 {
            let typed = self.terminals.get(&id).and_then(|t| t.written).unwrap_or(self.began);
            return Reply::Text { text: format!("still {}", typed.elapsed().as_millis()) };
        }
        let kept = self.held.get(&id);
        if mark != 0 && kept.is_none_or(|kept| kept.mark != mark) {
            return Reply::Text { text: "waiting".into() };
        }
        let Ok(pid) = Pid::try_from(pid) else { return nothing };
        // Told since the mark before, or with none since the last one.
        let after = kept.map_or(0, |kept| if mark != 0 { kept.before } else { kept.mark });
        let depth = |t: &Told| if t.pid == pid { Some(0) } else { t.above.iter().position(|&(above, _)| above == pid).map(|at| at + 1) };
        let nearest = kept.and_then(|kept| kept.told.iter().rev().filter(|t| t.after == after).filter_map(|t| Some((depth(t)?, t))).min_by_key(|(depth, _)| *depth));
        let text = match nearest.map(|(_, told)| told) {
            None => String::new(),
            // Taken back, and when by its own clock.
            Some(Told { argv: None, time, .. }) => format!("clear\n{time}\n"),
            // A word over lines could not be told apart: none is told.
            Some(Told { argv: Some(argv), .. }) if argv.iter().any(|word| word.contains('\n')) => String::new(),
            // When it told it, by its own clock, then its words.
            Some(Told { argv: Some(argv), time, .. }) => std::iter::once(format!("{time}\n")).chain(argv.iter().map(|word| format!("{word}\n"))).collect(),
        };
        Reply::Text { text }
    }
}

/// The programs above `pid` up to `program`, not counting either, each with
/// when it started: none where `program` is not above it within a few steps.
fn above(pid: Pid, program: Pid) -> Option<Vec<(Pid, u64)>> {
    let mut found = Vec::new();
    let mut at = pid;
    for _ in 0..16 {
        let parent = sys::process(at).map(|process| process.parent).filter(|parent| *parent > 1)?;
        if parent == program {
            return Some(found);
        }
        found.push((parent, sys::process(parent)?.started));
        at = parent;
    }
    None
}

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
use super::*;

/// How many programs of one Terminal are kept: one each time the chat goes
/// to its Terminal form.
const KEPT: usize = 8;

/// What the agent's own programs in one chat's Terminal told.
#[derive(Debug, Default)]
pub(super) struct Kept {
    told: Vec<Told>,
    /// The last mark the chat's own program told with: all its agent's
    /// program wrote in the Terminal before it was heard.
    mark: u64,
}

/// What one program told last: its command, or none where it took that back.
#[derive(Debug)]
struct Told {
    pid: Pid,
    /// The programs between it and the chat's, the one the chat started
    /// first: a launcher that did not hand its number on to the agent.
    above: Vec<Pid>,
    time: u64,
    argv: Option<Vec<String>>,
}

impl Core {
    /// A report heard in Terminal `id` that its chat's own program did not
    /// send, where the Terminal holds a chat whose program still runs:
    /// kept for the chat, and nothing else is done with it. Whether it was
    /// such. The chat's own report goes on as before, its mark kept.
    pub(super) fn held_report(&mut self, id: u32, heard: &resume::Heard, body: &[u8]) -> bool {
        let chat = |argv: &[String]| crate::chat::opened_by(argv).is_some();
        let terminals = &self.terminals;
        self.held.retain(|terminal, _| terminals.contains_key(terminal));
        if matches!(&heard.report, Some(resume::Report::Set { argv, .. }) if chat(argv)) {
            if let Some(mark) = resume::mark_of(body) {
                self.held.entry(id).or_default().mark = mark;
            }
            return false;
        }
        // A chat's program runs there still: what else tells there is what
        // it put in front of itself, its agent's own program.
        let Some(program) = self.chat_program(id) else { return false };
        // The chat's program takes back what it told: that is its own.
        if heard.pid == program {
            return false;
        }
        let told = &mut self.held.entry(id).or_default().told;
        if told.iter().any(|t| t.pid == heard.pid && t.time > heard.time) {
            return true;
        }
        told.retain(|t| t.pid != heard.pid);
        let argv = match &heard.report {
            Some(resume::Report::Set { argv, .. }) => Some(argv.clone()),
            // Taken back, or no good: it holds none it can name.
            Some(resume::Report::Clear) | None => None,
        };
        told.push(Told { pid: heard.pid, above: above(heard.pid, program), time: heard.time, argv });
        if told.len() > KEPT {
            told.remove(0);
        }
        true
    }

    /// The chat program that runs in Terminal `id`, as it told.
    fn chat_program(&self, id: u32) -> Option<Pid> {
        let runs = |pid: Pid, r: &crate::layout::Resume| sys::process(pid).is_some_and(|process| process.started == r.started);
        self.layout.resumes_by(id).find(|(pid, r)| crate::chat::opened_by(&r.argv).is_some() && runs(*pid, r)).map(|(pid, _)| pid)
    }

    /// `Held`: what program `pid` in Terminal `id` told last, for that
    /// Terminal's chat program alone; any other caller hears nothing, and
    /// nothing is changed by asking.
    pub(super) fn held_told(&self, client: RawFd, id: u32, pid: u32, mark: u64) -> Reply {
        let nothing = Reply::Text { text: String::new() };
        let caller = sys::peer_pid(client).and_then(|caller| Pid::try_from(caller).ok());
        if caller.is_none() || caller != self.chat_program(id) {
            return nothing;
        }
        let kept = self.held.get(&id);
        if mark != 0 && kept.is_none_or(|kept| kept.mark != mark) {
            return Reply::Text { text: "waiting".into() };
        }
        let Ok(pid) = Pid::try_from(pid) else { return nothing };
        let told = kept.and_then(|kept| kept.told.iter().rev().find(|t| t.pid == pid || t.above.contains(&pid)));
        let text = match told {
            None => String::new(),
            Some(Told { argv: None, .. }) => "clear".to_owned(),
            // A word over lines could not be told apart: none is told.
            Some(Told { argv: Some(argv), .. }) if argv.iter().any(|word| word.contains('\n')) => String::new(),
            // When it told it, by its own clock, then its words.
            Some(Told { argv: Some(argv), time, .. }) => std::iter::once(format!("{time}\n")).chain(argv.iter().map(|word| format!("{word}\n"))).collect(),
        };
        Reply::Text { text }
    }
}

/// The programs above `pid` up to `program`'s, not counting either: none
/// where `program` is not above it within a few steps.
fn above(pid: Pid, program: Pid) -> Vec<Pid> {
    let mut found = Vec::new();
    let mut at = pid;
    for _ in 0..8 {
        let Some(parent) = sys::process(at).map(|process| process.parent).filter(|parent| *parent > 1) else { return Vec::new() };
        if parent == program {
            return found;
        }
        found.push(parent);
        at = parent;
    }
    Vec::new()
}

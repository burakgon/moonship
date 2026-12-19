//! Who asked, as this Core sees it: the one answer every part reads, by
//! [`crate::who::judge`] over this computer's processes and Terminals.
//! Nothing else here places a process; what only a person asks is in
//! [`crate::who::TABLE`], and refused before any part sees it.
use super::*;
use crate::who::{Need, Seen, Who};

impl Core {
    /// Who process `pid` is: a person, or a program, with its Terminal
    /// where one is known. One that cannot be seen is a program.
    pub(super) fn who(&self, pid: Option<u32>) -> Who {
        crate::who::judge(pid, &Facts { core: self, keeper: std::os::unix::process::parent_id() as Pid, own: std::process::id() as Pid })
    }

    /// Who asks on `client`.
    pub(super) fn who_asks(&self, client: RawFd) -> Who {
        self.who(sys::peer_pid(client))
    }

    /// What the table says of `request`, from `client`: the words that
    /// refuse it where only a person asks it and a program does.
    pub(super) fn refused(&self, client: RawFd, request: &Request) -> Option<String> {
        match crate::who::need(request) {
            Need::Person(cannot) => self.who_asks(client).refuse(cannot).err(),
            Need::Anyone | Need::Own(_) | Need::Marked { .. } => None,
        }
    }

    /// The live Terminal whose session process `pid` is in, or whose
    /// terminal is its controlling one.
    fn terminal_of_session(&self, pid: Pid) -> Option<u32> {
        let session = sys::session(pid);
        let tty = sys::process(pid).and_then(|process| process.tty);
        let live = self.terminals.iter().filter(|(id, _)| self.live(**id));
        live.into_iter()
            .find(|(_, t)| session == Some(t.pid) || tty.is_some() && sys::process(t.pid).and_then(|process| process.tty) == tty)
            .map(|(&id, _)| id)
    }
}

/// This computer, as the Core knows it.
struct Facts<'a> {
    core: &'a Core,
    /// The Keeper that started this Core, as it starts each Terminal's
    /// program.
    keeper: Pid,
    own: Pid,
}

impl Seen for Facts<'_> {
    fn terminal(&self, pid: Pid) -> Option<u32> {
        let core = self.core;
        let here = |id: u32, t: &Terminal| !t.ended && t.exit_status.is_none() && (t.pid == pid || core.layout.shown_from_background(id) == Some(pid));
        core.terminals.iter().find(|(id, t)| here(**id, t)).map(|(&id, _)| id)
    }

    fn keeper(&self, pid: Pid) -> bool {
        pid == self.keeper
    }

    fn other_keeper(&self, pid: Pid) -> bool {
        pid != self.keeper && crate::who::is_keeper(pid)
    }

    fn core(&self, pid: Pid) -> bool {
        pid == self.own
    }

    fn parent(&self, pid: Pid) -> Option<Pid> {
        sys::parent(pid)
    }

    fn names(&self, pid: Pid) -> Vec<String> {
        let name = sys::process(pid).map(|process| process.name);
        let path = sys::program_path(pid).and_then(|path| Some(path.file_name()?.to_str()?.to_owned()));
        name.into_iter().chain(path).collect()
    }

    fn session(&self, pid: Pid) -> Option<Pid> {
        sys::session(pid)
    }

    fn of_session(&self, pid: Pid) -> Option<u32> {
        self.core.terminal_of_session(pid)
    }

    fn ended(&self, session: Pid) -> bool {
        self.core.terminals.values().any(|t| t.pid == session && sys::parent(session).is_none())
    }

    fn borrowed(&self, pid: Pid, opening: bool) -> Option<u32> {
        let core = self.core;
        // Its Terminal was opened a moment ago and the Keeper's word of
        // its program is still on its way: the one such Terminal.
        if opening {
            let mut opening = core.terminals.iter().filter(|(_, t)| t.pid == 0 && !t.ended && t.exit_status.is_none());
            return match (opening.next(), opening.next()) {
                (Some((&id, _)), None) => Some(id),
                _ => None,
            };
        }
        // What one server of Codex's runs for all of a person's Codex: the
        // Terminal that shows the conversation it names.
        let thread = codex::runs(pid)?;
        let shows = |id: &u32| core.layout.conversation(*id).is_some_and(|shown| shown.agent == "codex" && shown.session == thread);
        let chats = || core.layout.chats().into_iter().map(|(id, _)| id).find(|&id| core.live(id) && crate::chat::session_of(id).as_deref() == Some(&thread));
        core.terminals.keys().copied().find(|id| core.live(*id) && shows(id)).or_else(chats)
    }
}

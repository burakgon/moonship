//! The Core's side of the updates and installs of agents (ADR 0069): it
//! keeps them, runs one after another, each once no agent it could hurt is
//! at work, and tells every window how each stands. A Terminal of one is
//! laid aside: held here and by the Keeper as every other, but in no list,
//! no count and no question, until the person asks to see it.

pub(super) mod looks;

use super::*;
use crate::updates::asks::{self, Mode};
use crate::updates::{Book, Entry, GONE, Kind, State, UNHEARD};
use looks::Looks;

/// The timer that looks once a second at the one that runs: whether it
/// asks something.
pub(super) const TIMER: usize = (1 << 39) + 1;
const LOOKS_EVERY: Duration = Duration::from_secs(1);

#[derive(Default)]
pub(super) struct Updates {
    book: Book,
    /// As its file has it, and the Keeper whose Terminals it names, with
    /// when this computer began.
    kept: Book,
    owner: restore::Owner,
    boot: u64,
    /// Why the file could not be written, the last time.
    failed: Option<String>,
    /// How the program of the one that runs reads its terminal, and how
    /// much it had printed when, that it printed nothing since.
    mode: Mode,
    still: Option<(u64, Instant)>,
    /// The timer is set.
    armed: bool,
    /// One may begin that could not before.
    due: bool,
    /// The looks for what is newer that nobody asked for.
    looks: Looks,
}

impl Updates {
    pub(super) fn load(owner: restore::Owner) -> Updates {
        let boot = sys::booted_at().unwrap_or(0);
        let book = Book::load(Book::path().as_deref(), owner, boot);
        Updates { kept: Book::default(), book, owner, boot, due: true, looks: Looks::new(), ..Updates::default() }
    }

    /// Whether Terminal `id` is one of theirs that nobody sees.
    pub(super) fn hides(&self, id: u32) -> bool {
        self.book.entries.iter().any(|entry| entry.terminal == Some(id) && !entry.shown)
    }

    /// As the windows are told of them.
    pub(super) fn told(&self) -> String {
        crate::updates::told(&self.book.entries)
    }

    /// Writes what changed, at once: a crash and a restart find it as it is.
    fn keep(&mut self) {
        if self.book == self.kept {
            return;
        }
        let Some(path) = Book::path() else { return };
        let failed = self.book.keep(&path, self.owner, self.boot).err().map(|reason| format!("{}: {reason}", path.display()));
        if let Some(reason) = failed.as_ref().filter(|_| failed != self.failed) {
            eprintln!("moonship: {reason}");
        }
        self.failed = failed;
        self.kept = self.book.clone();
    }

    /// Notes what the one with number `id` came to, and why. The Terminal
    /// that nothing needs any more is given back.
    fn settle(&mut self, id: u32, state: State) -> Option<u32> {
        (self.mode, self.still, self.due) = (Mode::default(), None, true);
        self.book.settle(id, state, now())
    }
}

/// In seconds since 1970.
fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

impl Core {
    /// Once a turn: begins what may begin, and notes what ended without a
    /// word.
    pub(super) fn tend_updates(&mut self) {
        if self.updates.book.entries.is_empty() && self.updates.kept.entries.is_empty() {
            return self.updates.keep();
        }
        self.forget_update_terminals();
        if let Some(entry) = self.updates.book.running() {
            let terminal = entry.terminal.and_then(|id| self.terminals.get(&id));
            if terminal.is_none_or(|t| t.ended || t.exit_status.is_some()) {
                // Nothing was kept yet: this Core just took them over.
                let state = unsaid(entry.kind, terminal.map(|t| t.exit_status), self.updates.kept.entries.is_empty());
                self.settle_update(entry.id, state);
            }
        }
        if std::mem::take(&mut self.updates.due) || self.layout_changed || !self.changed.is_empty() {
            while let Some(id) = self.next_update() {
                self.begin_update(id);
            }
        }
        if self.updates.book.running().is_some() && !self.updates.armed {
            self.updates.armed = self.kq.after(TIMER, LOOKS_EVERY).is_ok();
        }
        self.layout_changed |= self.updates.book != self.updates.kept;
        self.updates.keep();
    }

    /// Notes what the one with number `id` came to, and closes its Terminal
    /// where nothing needs it.
    fn settle_update(&mut self, id: u32, state: State) {
        if let Some(terminal) = self.updates.settle(id, state) {
            self.close(terminal);
        }
    }

    /// The Terminals of theirs that are over and that nothing needs, closed;
    /// those the person closed, forgotten.
    fn forget_update_terminals(&mut self) {
        let mut done = Vec::new();
        for entry in &mut self.updates.book.entries {
            let Some(id) = entry.terminal else { continue };
            match self.terminals.get(&id) {
                None => (entry.terminal, entry.shown) = (None, false),
                Some(t) if entry.state == State::Done && !entry.shown && t.ended => done.push(id),
                Some(_) => {}
            }
        }
        for id in done {
            self.close(id);
            self.updates.book.entries.iter_mut().filter(|entry| entry.terminal == Some(id)).for_each(|entry| entry.terminal = None);
        }
    }

    /// The one that begins now, the rest told what they wait for.
    fn next_update(&mut self) -> Option<u32> {
        let (terminals, layout) = (&self.terminals, &self.layout);
        self.updates.book.next(|entry| terminals.iter().filter(|(id, t)| runs(entry, **id, t, layout).is_some_and(|status| matches!(status.as_str(), "working" | "blocked"))).count())
    }

    fn begin_update(&mut self, id: u32) {
        let Some(entry) = self.updates.book.get(id) else { return };
        let exe = self.exe.to_str().unwrap_or_default();
        let argv = match entry.kind {
            Kind::Update => crate::versions::aside(exe, id, &entry.profile),
            // It brings the next one into its own place.
            Kind::Moonship => crate::updates::own::aside(self.installed().to_str().unwrap_or_default(), id),
            Kind::Install => crate::app::welcome::catalogue::aside(exe, id, &entry.profile),
        };
        let opened = self.open_aside(argv);
        self.settle_update(id, if opened.is_ok() { State::Runs } else { State::Failed("Moonship could not start it".into()) });
        if let (Some(entry), Ok(terminal)) = (self.updates.book.get_mut(id), opened) {
            (entry.terminal, entry.shown) = (Some(terminal), false);
        }
    }

    /// Opens a Terminal that nobody sees and that runs `argv`, this very
    /// Moonship, in the home folder with what this computer's Terminals
    /// start with.
    fn open_aside(&mut self, argv: Vec<String>) -> io::Result<u32> {
        let program = argv.first().cloned().filter(|program| program.starts_with('/')).ok_or(io::ErrorKind::NotFound)?;
        let (_, _, theirs) = crate::cli::local_shell(&crate::settings::current());
        let id = self.next_id;
        let env = program_env(&self.runtime, &self.exe, id, &theirs, None);
        self.send_keeper(&ToKeeper::Open { id, program, argv, env: env.iter().map(|(k, v)| format!("{k}={v}")).collect(), cwd: home(), cols: COLS, rows: ROWS });
        self.terminals.insert(id, Terminal::opening());
        self.next_id += 1;
        Ok(id)
    }

    /// Makes the Terminal of one a tab like every other, in front: where it
    /// asks something, the person answers it there.
    fn show_update(&mut self, id: u32) -> Result<Reply, String> {
        let entry = self.updates.book.get(id).ok_or(GONE)?;
        let Some(terminal) = entry.terminal.filter(|id| self.terminals.contains_key(id)) else { return Err(GONE.into()) };
        if !entry.shown {
            let name = match entry.kind {
                Kind::Install => format!("Install {}", entry.title),
                Kind::Moonship if !entry.on.is_empty() => format!("Update Moonship on {}", entry.on),
                _ => format!("Update {}", entry.title),
            };
            if let Some(entry) = self.updates.book.get_mut(id) {
                entry.shown = true;
            }
            let program = self.exe.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
            self.layout.set_program(terminal, program);
            self.layout.set_folder(terminal, home());
            if let Some(workspace) = self.workspace_for(None, &home()) {
                self.layout.workspaces.insert(terminal, workspace);
                self.projects.changed();
            }
            self.layout.add(terminal);
            let _ = self.layout.rename(terminal, &name);
            self.changed.insert(terminal);
        }
        self.layout.focus(terminal)?;
        self.keep_layout_now();
        Ok(Reply::Opened { id: terminal })
    }

    /// The timer went off: how the one that runs stands.
    pub(super) fn update_timer(&mut self) {
        self.updates.armed = false;
        let Some(entry) = self.updates.book.running() else { return };
        let (id, was) = (entry.id, entry.state.clone());
        let Some(t) = entry.terminal.and_then(|terminal| self.terminals.get(&terminal)) else { return };
        let since = match self.updates.still {
            Some((received, since)) if received == t.received => since,
            _ => {
                self.updates.still = Some((t.received, Instant::now()));
                Instant::now()
            }
        };
        let still = since.elapsed();
        let (line, above) = under_the_cursor(&t.screen);
        let now = match asks::asks(self.updates.mode, still, &line, &above) {
            Some(says) => State::Asks(says),
            None if still >= asks::QUIET => State::Quiet(still.as_secs() / 60),
            None => State::Runs,
        };
        // Nobody is there to answer one that began by itself, and it holds
        // the others up.
        if entry.by_itself && !entry.shown && let Some(why) = looks::given_up(&now, still) {
            let terminal = entry.terminal;
            if matches!(now, State::Asks(_)) {
                self.updates.book.leave(id);
            }
            self.settle_update(id, State::Failed(why));
            return terminal.into_iter().for_each(|terminal| self.close(terminal));
        }
        if now != was
            && let Some(entry) = self.updates.book.get_mut(id)
        {
            entry.state = now;
        }
    }

    /// What windows, commands and the programs that run them ask.
    pub(super) fn updates_request(&mut self, client: RawFd, words: &[String]) -> Reply {
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        match self.updates_asked(client, &words) {
            Ok(reply) => reply,
            Err(reason) => Reply::Failed { reason },
        }
    }

    fn updates_asked(&mut self, client: RawFd, words: &[&str]) -> Result<Reply, String> {
        let number = |word: &str| word.parse::<u32>().map_err(|_| format!("not a number: {word}"));
        let left = match words {
            ["list"] => Vec::new(),
            ["start", asked @ ..] => {
                let asked = asked.iter().map(|word| Entry::from_asked(word).ok_or("That names no agent to update.")).collect::<Result<Vec<_>, _>>()?;
                self.updates.book.start(asked)
            }
            ["now", id] => {
                self.updates.book.get_mut(number(id)?).filter(|entry| entry.state.to_begin()).ok_or(GONE)?.now = true;
                Vec::new()
            }
            ["out", id] => {
                self.updates.book.out(number(id)?)?;
                Vec::new()
            }
            ["again", id] => self.updates.book.again(number(id)?)?.into_iter().collect(),
            // What this computer does of itself: as its settings have it now,
            // or from now on.
            ["by-itself"] => return Ok(Reply::Text { text: self.look_as_set() }),
            ["by-itself", what, how] => {
                crate::updates::itself::set(what, how)?;
                return Ok(Reply::Text { text: self.look_as_set() });
            }
            ["away"] => self.updates.book.away(None),
            ["away", id] => self.updates.book.away(Some(number(id)?)),
            ["show", id] => return self.show_update(number(id)?),
            // What a window of here says of itself: whether it takes the new
            // Moonship on later, once nothing is lost by it.
            ["window", id, says] => {
                self.updates.book.get_mut(number(id)?).filter(|entry| entry.kind == Kind::Moonship && entry.state == State::Done).ok_or(GONE)?.window = *says == "waits";
                Vec::new()
            }
            [word @ ("mine" | "told" | "mode" | "ended"), id, rest @ ..] => return self.update_told(client, word, number(id)?, rest),
            _ => return Err("moonship agents update --help says what there is".into()),
        };
        for terminal in left {
            self.close(terminal);
        }
        self.updates.due = true;
        // Told as it stands once what may begin began.
        self.tend_updates();
        Ok(Reply::Text { text: crate::updates::told(&self.updates.book.entries) })
    }

    /// What the program that runs one tells of it: heard from that program
    /// alone, by the Terminal it runs in.
    fn update_told(&mut self, client: RawFd, word: &str, id: u32, rest: &[&str]) -> Result<Reply, String> {
        let asker = self.who_asks(client).terminal();
        let entry = self.updates.book.get_mut(id).filter(|entry| entry.terminal.is_some() && entry.terminal == asker).ok_or(GONE)?;
        let shown = entry.shown;
        let told = rest.first().and_then(|word| crate::chat::js::J::parse(word)).unwrap_or_default();
        let said = |key: &str| told.str(key).map(str::to_owned);
        match word {
            // What it is to do.
            "mine" => return Ok(Reply::Text { text: crate::updates::told(std::slice::from_ref(entry)) }),
            "mode" => self.updates.mode = Mode::of(rest.first().copied().unwrap_or_default()),
            "told" => {
                (entry.from, entry.to) = (said("from").unwrap_or_default(), said("to").unwrap_or_default());
            }
            _ if told.str("state") == Some("done") => {
                entry.to = said("now").unwrap_or_default();
                let (terminals, layout) = (&self.terminals, &self.layout);
                entry.kept = if told.flag("same") { 0 } else { terminals.iter().filter(|(id, t)| t.asleep().is_none() && runs(entry, **id, t, layout).is_some()).count() };
                // An agent that was not here is set up by the person's yes.
                if entry.kind == Kind::Install {
                    self.set_up.look();
                }
                self.settle_update(id, State::Done);
            }
            _ => self.settle_update(id, State::Failed(said("says").unwrap_or_default())),
        }
        self.tend_updates();
        Ok(Reply::Text { text: if shown { "shown" } else { "aside" }.into() })
    }
}

/// What one is told as that ended without a word: `status` is what its
/// program ended with, where its Terminal is there yet. That program ends
/// with 0 once it told how it went, whatever came of it, so where no one
/// heard it a Moonship was here that does not listen, one of before put
/// back for a while. There the person may have closed its tab too, which a
/// Core that `took_over` does not know. Else it was stopped.
fn unsaid(kind: Kind, status: Option<Option<i32>>, took_over: bool) -> State {
    let unheard = status.map_or(took_over, |status| status == Some(0));
    let what = if kind == Kind::Install { "install" } else { "update" };
    State::Failed(if unheard { UNHEARD.into() } else { format!("The {what} was stopped before it was done") })
}

/// How the agent in Terminal `id` stands where it runs the program of
/// `entry`: none where it runs another, or no agent.
fn runs(entry: &Entry, id: u32, t: &Terminal, layout: &Layout) -> Option<String> {
    if t.ended || t.exit_status.is_some() || entry.kind != Kind::Update || layout.gone(id) {
        return None;
    }
    let facts = facts(id, t, layout);
    let agent = Agent::offered(if facts.app.is_empty() { &facts.program } else { &facts.app })?;
    let profile = Some(layout.profile(id)).filter(|profile| !profile.is_empty()).unwrap_or(agent.name());
    entry.of(profile).then_some(facts.status)
}

/// The line a program's cursor stands in, up to it, and the last one above
/// it that says anything.
fn under_the_cursor(screen: &vt::Screen) -> (String, String) {
    let (rows, cursor) = (screen.rows(), screen.cursor());
    let above = rows.iter().take(cursor.row).rev().find(|row| !row.trim().is_empty()).cloned().unwrap_or_default();
    (rows.into_iter().nth(cursor.row).unwrap_or_default(), above)
}

fn home() -> String {
    std::env::var("HOME").ok().filter(|home| home.starts_with('/')).unwrap_or_else(|| "/".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_that_was_stopped_is_told_so_and_of_one_nobody_heard_nothing_is_claimed() {
        let says = |status: Option<Option<i32>>, took_over: bool| match unsaid(Kind::Update, status, took_over) {
            State::Failed(why) => why,
            other => panic!("{other:?}"),
        };
        let stopped = "The update was stopped before it was done";
        // It went to its end, and a Moonship that does not listen was there.
        assert_eq!((says(Some(Some(0)), true), says(Some(Some(0)), false)), (UNHEARD.into(), UNHEARD.into()));
        // Its tab was closed: under this Core as it ran, or before it came.
        assert_eq!((says(None, false), says(None, true)), (stopped.into(), UNHEARD.into()));
        // The system or the person ended it, or its Terminal alone is known to have.
        assert_eq!((says(Some(Some(137)), true), says(Some(None), true)), (stopped.into(), stopped.into()));
        assert_eq!(unsaid(Kind::Install, None, false), State::Failed("The install was stopped before it was done".into()));
    }
}

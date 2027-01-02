//! The Terminals started again, in the login the window is of (ADR-0052). A
//! Keeper stays in the login it was begun in, and no process moves to
//! another: so the App quits, a helper ends that Keeper and its Core, which
//! leaves the tabs kept as before a reboot, and opens the App, which starts a
//! Keeper of its own and brings them back.

use crate::agents::Agent;
use crate::bridge::Keeper;
use crate::layout::{Layout, Resume};
use crate::runtime::Runtime;
use crate::sys::Waits as _;
use crate::wire::{Reply, Request};
use crate::{chat, cli, projects, restore, resume, sys};
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

/// How long the Core has for each thing it is asked here.
const ANSWERS: Duration = Duration::from_secs(5);
/// How long the App has to quit: an update that is ready goes in as it does.
const QUITS: Duration = Duration::from_secs(120);
/// How long the Keeper and the Core have to end: what does not leave when it
/// is hung up is killed a second later, on a busy Mac later still.
const ENDS: Duration = Duration::from_secs(15);

/// The Keeper of this computer, where it is of another login than this
/// process, which is at the screen.
pub fn elsewhere() -> Option<Keeper> {
    Keeper::current().ok().filter(|keeper| crate::login::another(keeper.pid))
}

/// Ends a Keeper of another login that holds no Terminal: nothing runs in it,
/// so there is nothing to ask, and the next, in this login, takes up the tabs
/// that wait to be brought back. Whether it did: not where it does not say in
/// time what it holds.
pub fn end_empty() -> bool {
    let holds_none = || matches!(cli::ask_running_within(&Request::Layout, ANSWERS), Ok(Some(Reply::Sidebar(sidebar))) if sidebar.rows.is_empty());
    // Once its Core has answered, a Keeper is sure to be the one its file
    // names.
    let Some(keeper) = elsewhere().filter(|_| holds_none()).and_then(|_| elsewhere()) else { return false };
    let ended = end(keeper);
    if let Err(why) = &ended {
        eprintln!("moonship: a Core of another login did not end: {why}");
    }
    ended.is_ok()
}

/// What goes on in the Terminals, as the question about starting them again
/// tells it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Held {
    /// The Terminals whose agent is at work, each with its name.
    pub working: Vec<(u32, String)>,
    /// The programs that run and do not come back, each name once.
    pub running: Vec<String>,
    /// The Terminals where something is typed for an agent and not sent, as
    /// far as its screen is read.
    pub unsent: Vec<u32>,
    /// Those whose tabs come back.
    pub back: Vec<u32>,
    /// Those of them where an agent did not tell how to open its
    /// conversation again, or it cannot be: a shell stands there then.
    pub apart: Vec<u32>,
    /// Those whose tabs do not.
    pub gone: Vec<u32>,
    /// Whether an agent's conversation comes back in one of them.
    pub conversations: bool,
    /// Whether what comes back is kept on the disk, as it is now.
    pub kept: bool,
}

impl Held {
    /// Whether more would end now, or be lost, than the person was told in
    /// `said`.
    pub fn beyond(&self, said: &Held) -> bool {
        let more = |now: &[u32], then: &[u32]| now.iter().any(|id| !then.contains(id));
        let working = |held: &Held| held.working.iter().map(|(id, _)| *id).collect::<Vec<_>>();
        more(&working(self), &working(said))
            || more(&self.unsent, &said.unsent)
            || more(&self.apart, &said.apart)
            || more(&self.gone, &said.gone)
            || self.running.iter().any(|name| !said.running.contains(name))
            || !self.kept
    }

    /// `name` runs, or what nobody can name.
    fn runs(&mut self, name: &str) {
        let name = if name.is_empty() { "A program" } else { name };
        if !self.running.iter().any(|known| known == name) {
            self.running.push(name.to_owned());
        }
    }
}

/// What the Terminals of `keeper` hold, as its Core tells it. Of one that does
/// not answer it is known that something may run, and what is on the disk.
/// Never on the window's thread: a Core at work takes its time.
pub fn held(keeper: Keeper) -> Held {
    read(keeper).unwrap_or_else(|why| {
        eprintln!("moonship: what runs in the Terminals of another login cannot be told: {why}");
        let kept = kept(keeper);
        let mut held = Held { kept: kept.is_some(), back: kept.map(|kept| kept.terminals()).unwrap_or_default(), ..Held::default() };
        held.runs("");
        held
    })
}

/// What is kept on the disk of the Terminals of `keeper`: none, where the file
/// tells of another's.
fn kept(keeper: Keeper) -> Option<Layout> {
    let saved = restore::read(&restore::path()?)?;
    ((saved.owner.0 as sys::Pid, saved.owner.1) == (keeper.pid, keeper.started)).then_some(saved.layout)
}

fn read(keeper: Keeper) -> io::Result<Held> {
    let mut core = cli::connect_running()?.ok_or(io::ErrorKind::NotConnected)?;
    core.reads_within(Some(ANSWERS))?;
    core.writes_within(Some(ANSWERS))?;
    let mut ask = |request: &Request| cli::exchange(&mut core, request);
    let odd = || io::Error::other("the Core answered oddly");
    let Reply::Sidebar(sidebar) = ask(&Request::Layout)? else { return Err(odd()) };
    let Reply::Agents { agents } = ask(&Request::Status)? else { return Err(odd()) };
    let Reply::Directory(live) = ask(&Request::Directory)? else { return Err(odd()) };
    // The Core has written what comes back before it heard the first of
    // these.
    let (kept, temps) = (kept(keeper), projects::temps_now());
    let temp = |id: u32| sidebar.workspaces.iter().any(|(of, workspace)| *of == id && temps.contains(workspace));
    // As the Core takes up what an agent told of its conversation.
    let leads_back = |told: &Resume| {
        let there = told.cwd.is_empty() || Path::new(&told.cwd).is_dir();
        there && told.uid == sys::uid() && resume::trusted(&told.argv).is_some()
    };
    let mut held = Held { kept: true, ..Held::default() };
    let mut roots = Vec::new();
    sidebar.rows.iter().for_each(|row| row.terminals(&mut roots));
    for id in sidebar.helpers.in_order(roots) {
        // What an agent finished stays told of its Terminal, also once it is
        // gone and another program runs there.
        let agent = agents.iter().find(|agent| agent.id == id && live.iter().any(|one| one.terminal == id));
        let app = agent.map(|agent| agent.app.as_str()).unwrap_or_default();
        let known = Agent::offered(app);
        let title = known.map_or(app, |agent| agent.title());
        // One that is guessed does not tell its name. What reports as an
        // agent under a name of its own has no conversation to open.
        let converses = known.is_some() || agent.is_some() && app.is_empty();
        // One that sleeps does so afterwards too, with nothing to lose.
        let asleep = agent.is_some_and(|agent| agent.status == "asleep");
        let resumes = match kept.as_ref().filter(|kept| kept.contains(id)) {
            Some(kept) => {
                held.back.push(id);
                let resumes = !asleep && kept.resumes(id).any(leads_back);
                if converses && !resumes && !asleep {
                    held.apart.push(id);
                }
                resumes
            }
            None => {
                held.gone.push(id);
                held.kept &= temp(id);
                false
            }
        };
        if asleep {
            continue;
        }
        held.conversations |= resumes;
        if agent.is_some_and(|agent| matches!(agent.status.as_str(), "working" | "blocked") || crate::claude::left_running(&agent.message)) {
            held.working.push((id, if title.is_empty() { "An agent" } else { title }.to_owned()));
        } else if !resumes && !converses && let Reply::Foreground { name, busy: true } = ask(&Request::Foreground { id })? {
            held.runs(if title.is_empty() { &name } else { title });
        }
        // What stands in a chat's field is kept, and is there again.
        let chat = sidebar.chats.iter().any(|(chat, _)| *chat == id);
        if !chat && converses && chat::unsent_there(id, known) {
            held.unsent.push(id);
        }
    }
    Ok(held)
}

/// What opens the App in `bundle` once a process is gone, whose number and
/// more follow: a program of its own, which outlives this one. `behind` leaves
/// in front what a person works in. After an update it is the program of the
/// version before, which stays until the new one has come up.
pub fn helper(bundle: &Path, behind: bool) -> std::process::Command {
    use std::os::unix::process::CommandExt;
    let mut helper = std::process::Command::new(crate::update::back::opener(bundle));
    helper.arg("relaunch").args(behind.then_some("--behind")).process_group(0);
    helper.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    helper
}

/// The same where the system ends this process for something it did, of which no
/// panic tells: what is to be started then is made ready now. It opens behind
/// where `front` does not say that a person has this one before them.
pub fn leaves(bundle: &Path, front: &'static std::sync::atomic::AtomicBool) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt as _;
    let words = |behind: bool| {
        let all = [&b"relaunch"[..]].into_iter().chain(behind.then_some(&b"--behind"[..]));
        let (pid, of) = (std::process::id().to_string(), bundle.as_os_str().as_bytes());
        all.chain([pid.as_bytes(), of]).map(std::ffi::CString::new).collect::<Result<Vec<_>, _>>()
    };
    sys::heir::leaves(&crate::update::back::opener(bundle), [words(false)?, words(true)?], front)
}

/// `moonship relaunch <pid> <bundle> <keeper> <started>`, which the App
/// starts as it quits to start the Terminals again: once the App, process
/// `pid`, is gone, ends that Keeper, which is of another login, and its Core;
/// then opens the App. One that is gone already, as after a second press or
/// one in another window, is not looked for again. One that does not end
/// leaves why, and the App, opened all the same, asks again.
pub fn relaunch(pid: &str, bundle: &str, keeper: &str, started: &str) -> Result<(), String> {
    let keeper = Keeper {
        pid: keeper.parse().map_err(|_| format!("not a process: {keeper}"))?,
        started: started.parse().map_err(|_| format!("not a time: {started}"))?,
    };
    crate::update::quit(pid, QUITS)?;
    if Keeper::current().is_ok_and(|now| now == keeper)
        && let Err(why) = end(keeper)
    {
        let _ = std::fs::write(Runtime::locate().again_file(), why);
    }
    crate::update::open(bundle, false)
}

/// Ends `keeper` and its Core, with all that runs in the Terminals, and waits
/// until both are gone.
fn end(keeper: Keeper) -> Result<(), String> {
    let until = Instant::now() + ENDS;
    cli::stop(Some(ENDS), ENDS)?;
    // It may have been told before, and be ending what it held still.
    while keeper.lives() {
        if Instant::now() > until {
            return Err("Moonship did not stop".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

/// Whether the Terminals were to be started again and the last try failed:
/// told once. What went wrong is a line of the log.
pub fn failed() -> bool {
    let file = Runtime::locate().again_file();
    let Ok(why) = std::fs::read_to_string(&file) else { return false };
    eprintln!("moonship: the Terminals could not be started again: {why}");
    let _ = std::fs::remove_file(file);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_would_end_beyond_what_was_said_is_asked_about_anew() {
        let said = Held { working: vec![(1, "Codex".into())], running: vec!["npm".into()], unsent: vec![2], back: vec![1, 2, 3], apart: vec![3], gone: vec![4], conversations: true, kept: true };
        // Less ends now, or comes back: nothing to say again.
        let less = Held { back: vec![1, 2, 3, 5], kept: true, ..Held::default() };
        assert!(!said.beyond(&said) && !less.beyond(&said));
        for more in [
            Held { working: vec![(3, "Codex".into())], ..said.clone() },
            Held { running: vec!["npm".into(), "cargo".into()], ..said.clone() },
            Held { unsent: vec![2, 3], ..said.clone() },
            Held { gone: vec![5], ..said.clone() },
            Held { apart: vec![2, 3], ..said.clone() },
            // The disk is full since.
            Held { kept: false, ..less },
        ] {
            assert!(more.beyond(&said), "{more:?}");
        }
    }
}

//! What Moonship does for Claude Code, which reports its Status itself but
//! not how to resume it: a hook, run as each session starts, that tells
//! the Core what the Program Resume Protocol has a program tell its
//! terminal. A hook has no terminal to write to, so it tells the Core.
//! Where Moonship's skill is set up, the hook also tells claude that it
//! runs in a Moonship Terminal, and which.

use crate::{agents, cli, core, hooks, json, resume, sys, wire};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The most the hook takes, in all: claude goes on only once it ends.
const BOUND: Duration = Duration::from_secs(1);

/// The most of an event the hook reads.
const EVENT_MAX: usize = 64 * 1024;

/// `moonship hook claude`: tells the Core how to resume the claude this
/// hook runs for, if it runs in a Moonship Terminal. Claude Code takes
/// what a hook prints into its conversation, so it prints only where
/// Moonship's skill is set up for Claude Code, and only what a claude in
/// a Moonship Terminal is to know: that it is, and which; else nothing,
/// whatever happens.
pub fn hook() {
    if agents::Agent::Claude.has_skill() {
        agents::tell_context(agents::Agent::Claude);
    }
    let _ = tell(Instant::now() + BOUND);
}

fn tell(deadline: Instant) -> Option<()> {
    let terminal: u32 = std::env::var("MOONSHIP_TERMINAL").ok()?.parse().ok()?;
    let token = std::env::var("OSC7577_TOKEN").ok()?;
    let event = event(deadline)?;
    let (session, cwd) = (event.get("session_id")?.as_str()?, event.get("cwd")?.as_str()?);
    let pid = agent()?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    let body = resume::signed(pid, now, &["claude", "--resume", session], Some(cwd), &token);
    let mut stream = cli::connect_running().ok()??;
    let left = deadline.checked_duration_since(Instant::now()).filter(|left| !left.is_zero())?;
    stream.set_write_timeout(Some(left)).ok()?;
    stream.set_read_timeout(Some(left)).ok()?;
    wire::send(&mut stream, &wire::Request::Report { id: terminal, body }.encode()).ok()?;
    // Whatever the Core answers, if it answers in time: an older Core does
    // not know the request.
    let _ = wire::receive(&mut stream, wire::MAX_FRAME);
    Some(())
}

/// The event Claude Code gives a hook on its input: one JSON object, taken
/// as soon as it is whole.
pub(crate) fn event(deadline: Instant) -> Option<json::Value> {
    let (sender, chunks) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let mut chunk = [0u8; 4096];
        while let Ok(n @ 1..) = std::io::stdin().read(&mut chunk) {
            if sender.send(chunk[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let mut text = Vec::new();
    loop {
        match chunks.recv_timeout(deadline.checked_duration_since(Instant::now())?) {
            Ok(chunk) => text.extend_from_slice(&chunk),
            Err(mpsc::RecvTimeoutError::Disconnected) => return json::parse(std::str::from_utf8(&text).ok()?),
            Err(mpsc::RecvTimeoutError::Timeout) => return None,
        }
        if text.len() > EVENT_MAX {
            return None;
        }
        if let Some(event) = std::str::from_utf8(&text).ok().and_then(json::parse) {
            return Some(event);
        }
    }
}

/// The agent the hook runs for: the nearest of its forebears that is no
/// shell, as Claude Code runs its hooks through `sh -c`.
fn agent() -> Option<sys::Pid> {
    let mut pid = std::os::unix::process::parent_id() as sys::Pid;
    for _ in 0..8 {
        if pid <= 1 {
            return None;
        }
        let process = sys::process(pid)?;
        if !core::SHELLS.contains(&process.name.as_str()) {
            return Some(pid);
        }
        pid = process.parent;
    }
    None
}

/// The command of Moonship's hook: run only in a Moonship Terminal, by the
/// binary that keeps it, wherever it is installed; whatever becomes of
/// it, claude goes on.
pub const COMMAND: &str = r#"[ -n "$MOONSHIP_EXE" ] && "$MOONSHIP_EXE" hook claude 2>/dev/null || true"#;

/// Where Claude Code reads its settings, hooks among them.
pub fn settings() -> Option<PathBuf> {
    Some(home()?.join("settings.json"))
}

/// Claude Code's own folder: where it keeps its settings and skills.
pub fn home() -> Option<PathBuf> {
    let home = || Some(PathBuf::from(std::env::var_os("HOME")?).join(".claude"));
    std::env::var_os("CLAUDE_CONFIG_DIR").filter(|dir| !dir.is_empty()).map(PathBuf::from).or_else(home)
}

pub use hooks::State;

/// Claude Code's settings file, and whether Moonship's hook is in it.
pub fn state() -> Option<(State, PathBuf)> {
    let path = settings()?;
    Some((hooks::state(&path, COMMAND), path))
}

/// Adds Moonship's hook to Claude Code's settings, or takes it away. Only
/// those bytes change: taken away, it leaves the file as it was. Why it
/// could not, if it could not, the settings file being known.
pub fn change(install: bool) -> Result<(), String> {
    let path = settings().ok_or("there is no home folder")?;
    if !path.parent().is_some_and(Path::is_dir) {
        return Err(format!("Claude Code not found: there is no {}", path.parent().unwrap_or(&path).display()));
    }
    hooks::change(&path, COMMAND, install)
}

/// `moonship hooks [install|remove]`: whether Claude Code runs Moonship's
/// hook, after adding it to its settings or taking it away if asked.
pub fn hooks(install: Option<bool>) -> Result<(), String> {
    let (_, path) = state().ok_or("there is no home folder")?;
    if let Some(install) = install {
        change(install).map_err(|why| format!("cannot change {}: {why}", path.display()))?;
    }
    let (state, path) = state().ok_or("there is no home folder")?;
    let state = match state {
        State::NotFound => "not found",
        State::NotInstalled => "not installed",
        State::Installed => "installed",
        State::Unreadable => "unreadable",
    };
    println!("claude\t{state}\t{}", path.display());
    Ok(())
}

/// Where the App keeps that it asked whether to add the hook, and what the
/// user answered: beside the restore file, in the user's state folder.
fn asked_file() -> Option<PathBuf> {
    Some(crate::restore::path()?.with_file_name("claude-hook"))
}

/// Whether the App has asked already.
pub fn asked() -> bool {
    asked_file().is_some_and(|file| file.exists())
}

/// Keeps that the App asked, and what the user answered.
pub fn answered(answer: &str) {
    let Some(file) = asked_file() else { return };
    let written = file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&file, format!("{answer}\n")));
    if let Err(e) = written {
        eprintln!("moonship: cannot write {}: {e}", file.display());
    }
}

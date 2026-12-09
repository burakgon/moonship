//! What Moonship does for Claude Code, which reports its Status itself but
//! not how to resume it: a hook, run as each session starts, that tells
//! the Core what the Program Resume Protocol has a program tell its
//! terminal. A hook has no terminal to write to, so it tells the Core.

use crate::{cli, core, json, resume, sys, wire};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The most the hook takes, in all: claude goes on only once it ends.
const BOUND: Duration = Duration::from_secs(1);

/// The most of an event the hook reads.
const EVENT_MAX: usize = 64 * 1024;

/// `moonship hook claude`: tells the Core how to resume the claude this
/// hook runs for, if it runs in a Moonship Terminal. Prints nothing,
/// whatever happens: Claude Code takes what a hook prints into its
/// conversation.
pub fn hook() {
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
fn event(deadline: Instant) -> Option<json::Value> {
    let (sender, chunks) = mpsc::channel();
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
fn settings() -> Option<PathBuf> {
    let home = || Some(PathBuf::from(std::env::var_os("HOME")?).join(".claude"));
    Some(std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).or_else(home)?.join("settings.json"))
}

/// Whether Claude Code runs Moonship's hook.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// No Claude Code: no folder for its settings.
    NotFound,
    NotInstalled,
    Installed,
    /// Its settings are not JSON as Moonship reads it.
    Unreadable,
}

/// Claude Code's settings file, and whether Moonship's hook is in it.
pub fn state() -> Option<(State, PathBuf)> {
    let path = settings()?;
    let state = match std::fs::read(&path) {
        _ if !path.parent().is_some_and(Path::is_dir) => State::NotFound,
        Err(e) if e.kind() == io::ErrorKind::NotFound => State::NotInstalled,
        Err(_) => State::Unreadable,
        Ok(bytes) => match std::str::from_utf8(&bytes).ok().and_then(json::parse) {
            None => State::Unreadable,
            Some(root) if ours(&root).is_some() => State::Installed,
            Some(_) => State::NotInstalled,
        },
    };
    Some((state, path))
}

/// Adds Moonship's hook to Claude Code's settings, or takes it away. Only
/// those bytes change: taken away, it leaves the file as it was. Why it
/// could not, if it could not, the settings file being known.
pub fn change(install: bool) -> Result<(), String> {
    let path = settings().ok_or("there is no home folder")?;
    if !path.parent().is_some_and(Path::is_dir) {
        return Err(format!("Claude Code not found: there is no {}", path.parent().unwrap_or(&path).display()));
    }
    let link = path.symlink_metadata().is_ok_and(|meta| meta.file_type().is_symlink());
    let file = if link { std::fs::canonicalize(&path).map_err(|e| e.to_string())? } else { path.clone() };
    let text = match std::fs::read(&file) {
        Ok(bytes) => Some(String::from_utf8(bytes).map_err(|_| "it is not UTF-8")?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.to_string()),
    };
    if install {
        if let Some(changed) = with_hook(text.as_deref().unwrap_or("{}"))? {
            // A new file ends its last line, as an editor would.
            write(&file, Some(if text.is_none() { changed + "\n" } else { changed }))?;
        }
    } else if let Some(changed) = text.as_deref().map(without_hook).transpose()?.flatten() {
        // What holds nothing goes, unless it is kept elsewhere.
        let empty = !link && json::parse(&changed).is_some_and(|root| children(&root).is_empty());
        write(&file, (!empty).then_some(changed))?;
    }
    Ok(())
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

/// Writes `text` to `file` in one step, keeping its mode, or removes it if
/// there is none.
fn write(file: &Path, text: Option<String>) -> Result<(), String> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let failed = |e: io::Error| e.to_string();
    let Some(text) = text else {
        return std::fs::remove_file(file).map_err(failed);
    };
    let mode = std::fs::metadata(file).map_or(0o600, |meta| meta.permissions().mode() & 0o7777);
    let name = file.file_name().ok_or_else(|| failed(io::ErrorKind::InvalidInput.into()))?;
    let temporary = file.with_file_name(format!(".{}.moonship", name.to_string_lossy()));
    let _ = std::fs::remove_file(&temporary);
    let mut out = std::fs::OpenOptions::new().write(true).create_new(true).mode(mode).open(&temporary).map_err(failed)?;
    out.write_all(text.as_bytes()).and_then(|()| out.sync_all()).map_err(failed)?;
    std::fs::set_permissions(&temporary, std::fs::Permissions::from_mode(mode)).map_err(failed)?;
    std::fs::rename(&temporary, file).map_err(failed)
}

/// `text` with Moonship's hook among its SessionStart hooks, or `None` if
/// it is there already.
fn with_hook(text: &str) -> Result<Option<String>, &'static str> {
    let root = json::parse(text).ok_or("it is not JSON as RFC 8259 has it")?;
    let unit = unit(text);
    if !matches!(root.kind, json::Kind::Object(_)) {
        return Err("it does not hold an object");
    }
    let Some(hooks) = root.get("hooks") else {
        return Ok(Some(appended(text, &root, &unit, |at| format!("\"hooks\": {}", hooks_object(at, &unit)))));
    };
    if !matches!(hooks.kind, json::Kind::Object(_)) {
        return Err("its hooks are not an object");
    }
    let Some(starts) = hooks.get("SessionStart") else {
        return Ok(Some(appended(text, hooks, &unit, |at| format!("\"SessionStart\": {}", session_start(at, &unit)))));
    };
    if !matches!(starts.kind, json::Kind::Array(_)) {
        return Err("its SessionStart hooks are not a list");
    }
    Ok(ours(&root).is_none().then(|| appended(text, starts, &unit, |at| group(at, &unit))))
}

/// `text` without Moonship's hook, wherever it is among its SessionStart
/// hooks, or `None` if it is not there. A list or an object left empty
/// goes with it, as the hook came with them.
fn without_hook(text: &str) -> Result<Option<String>, &'static str> {
    let mut text = text.to_owned();
    let mut changed = false;
    loop {
        let root = json::parse(&text).ok_or("it is not JSON as RFC 8259 has it")?;
        let Some(levels) = ours(&root) else { return Ok(changed.then_some(text)) };
        // The highest of the hook's containers it alone fills, which goes.
        let mut level = levels.len() - 1;
        while level > 0 && children(levels[level].0).len() == 1 {
            level -= 1;
        }
        let (container, index) = levels[level];
        let at = children(container);
        let cut = match (at.len(), index) {
            (1, _) => container.start + 1..container.end - 1,
            (n, i) if i + 1 == n => at[i - 1].1..at[i].1,
            (_, i) => at[i].0..at[i + 1].0,
        };
        text.replace_range(cut, "");
        changed = true;
    }
}

/// Where Moonship's hook is, if it is among the SessionStart hooks: each
/// container down to it, from the settings themselves, and which of its
/// children leads there.
fn ours(root: &json::Value) -> Option<[(&json::Value, usize); 4]> {
    let place = |container: &json::Value, name: &str| match &container.kind {
        json::Kind::Object(members) => members.iter().position(|member| member.name == name),
        _ => None,
    };
    let hooks = root.get("hooks")?;
    let starts = hooks.get("SessionStart")?;
    let json::Kind::Array(groups) = &starts.kind else { return None };
    groups.iter().enumerate().find_map(|(g, group)| {
        let list = group.get("hooks")?;
        let json::Kind::Array(commands) = &list.kind else { return None };
        let c = commands.iter().position(|hook| hook.get("command").and_then(json::Value::as_str) == Some(COMMAND))?;
        Some([(root, place(root, "hooks")?), (hooks, place(hooks, "SessionStart")?), (starts, g), (list, c)])
    })
}

/// Where each child of an array or an object starts and ends: a member
/// from its name to the end of its value.
fn children(container: &json::Value) -> Vec<(usize, usize)> {
    match &container.kind {
        json::Kind::Array(elements) => elements.iter().map(|element| (element.start, element.end)).collect(),
        json::Kind::Object(members) => members.iter().map(|member| (member.start, member.value.end)).collect(),
        _ => Vec::new(),
    }
}

/// `text` with a child added after the last of `container`'s, on a line of
/// its own, indented as the children before it are, written by `render`
/// for that indentation.
fn appended(text: &str, container: &json::Value, unit: &str, render: impl Fn(&str) -> String) -> String {
    let outer = indentation(text, container.start);
    let mut text = text.to_owned();
    match children(container).last() {
        None => {
            let at = format!("{outer}{unit}");
            text.replace_range(container.start + 1..container.end - 1, &format!("\n{at}{}\n{outer}", render(&at)));
        }
        Some(&(start, end)) => {
            let alone = text[..start].rsplit('\n').next().is_some_and(|before| before.trim_matches([' ', '\t']).is_empty());
            let at = if alone { indentation(&text, start).to_owned() } else { format!("{outer}{unit}") };
            text.insert_str(end, &format!(",\n{at}{}", render(&at)));
        }
    }
    text
}

/// The spaces and tabs that begin the line holding byte `at`.
fn indentation(text: &str, at: usize) -> &str {
    let line = text[..at].rfind('\n').map_or(0, |newline| newline + 1);
    let rest = &text[line..];
    &rest[..rest.len() - rest.trim_start_matches([' ', '\t']).len()]
}

/// One level of the file's indentation: that of its first indented line.
fn unit(text: &str) -> String {
    let first = text.lines().map(|line| indentation(line, line.len())).find(|indent| !indent.is_empty());
    first.unwrap_or("  ").to_owned()
}

/// A `"hooks"` object holding the SessionStart list, its first line at
/// indentation `at`.
fn hooks_object(at: &str, unit: &str) -> String {
    format!("{{\n{at}{unit}\"SessionStart\": {}\n{at}}}", session_start(&format!("{at}{unit}"), unit))
}

/// A SessionStart list holding Moonship's hook alone.
fn session_start(at: &str, unit: &str) -> String {
    format!("[\n{at}{unit}{}\n{at}]", group(&format!("{at}{unit}"), unit))
}

/// A group of hooks holding Moonship's alone, as Claude Code writes them.
fn group(at: &str, unit: &str) -> String {
    let [one, two, three] = [1, 2, 3].map(|n| format!("{at}{}", unit.repeat(n)));
    let command = quoted(COMMAND);
    format!("{{\n{one}\"hooks\": [\n{two}{{\n{three}\"type\": \"command\",\n{three}\"command\": {command},\n{three}\"timeout\": 5\n{two}}}\n{one}]\n{at}}}")
}

/// `text` as a JSON string.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for char in text.chars() {
        match char {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0}'..='\u{1f}' => out.push_str(&format!("\\u{:04x}", u32::from(char))),
            _ => out.push(char),
        }
    }
    out + "\""
}

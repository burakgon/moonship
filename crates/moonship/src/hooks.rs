//! A command hook that runs as each conversation of an agent starts, in
//! the JSON file where the agent reads its hooks: Claude Code's settings
//! and Codex's `hooks.json` hold them alike. Added and taken away as a
//! person would, every other byte of the file as it was.

use crate::json;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Whether an agent runs a hook.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// No agent: no folder for the file.
    NotFound,
    NotInstalled,
    Installed,
    /// The file is not JSON as Moonship reads it.
    Unreadable,
}

/// Whether the file at `path` runs `command` as a conversation starts.
pub fn state(path: &Path, command: &str) -> State {
    match std::fs::read(path) {
        _ if !path.parent().is_some_and(Path::is_dir) => State::NotFound,
        Err(e) if e.kind() == io::ErrorKind::NotFound => State::NotInstalled,
        Err(_) => State::Unreadable,
        Ok(bytes) => match std::str::from_utf8(&bytes).ok().and_then(json::parse) {
            None => State::Unreadable,
            Some(root) if ours(&root, "SessionStart", command).is_some() => State::Installed,
            Some(_) => State::NotInstalled,
        },
    }
}

/// Adds `command` to the SessionStart hooks of the file at `path`, or
/// takes it away. Only those bytes change: taken away, it leaves the file
/// as it was. The folder the file goes in must be there already. Why it
/// could not, if it could not.
pub fn change(path: &Path, command: &str, install: bool) -> Result<(), String> {
    let link = is_link(path);
    let file = kept(path)?;
    let text = match std::fs::read(&file) {
        Ok(bytes) => Some(String::from_utf8(bytes).map_err(|_| "it is not UTF-8")?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.to_string()),
    };
    if install {
        if let Some(changed) = with_hook(text.as_deref().unwrap_or("{}"), command)? {
            // A new file ends its last line, as an editor would.
            write(&file, Some(if text.is_none() { changed + "\n" } else { changed }), true)?;
        }
    } else if let Some(changed) = text.as_deref().map(|text| without_hook(text, command)).transpose()?.flatten() {
        // What holds nothing goes, unless it is kept elsewhere.
        let empty = !link && json::parse(&changed).is_some_and(|root| children(&root).is_empty());
        write(&file, (!empty).then_some(changed), true)?;
    }
    Ok(())
}

/// Whether `path` is a link to a file kept elsewhere, as a dotfiles folder
/// keeps one.
pub fn is_link(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|meta| meta.file_type().is_symlink())
}

/// The file to write for `path`: where a link leads, so that the link
/// stays one, else `path` itself.
pub fn kept(path: &Path) -> Result<PathBuf, String> {
    if is_link(path) { std::fs::canonicalize(path).map_err(|e| e.to_string()) } else { Ok(path.to_owned()) }
}

/// How many of the user's SessionStart hooks move when `command` goes
/// from the file at `path`: those Codex will ask about again, as it knows
/// the hooks it was told to trust by their places, each the number of its
/// group and its number in the group.
pub fn moved_by_removing(path: &Path, command: &str) -> usize {
    let places = |text: &str| -> Option<Vec<(usize, usize)>> {
        let root = json::parse(text)?;
        let json::Kind::Array(groups) = &root.get("hooks")?.get("SessionStart")?.kind else { return None };
        let mut places = Vec::new();
        for (g, group) in groups.iter().enumerate() {
            let Some(json::Kind::Array(hooks)) = group.get("hooks").map(|hooks| &hooks.kind) else { continue };
            let theirs = |hook: &&json::Value| hook.get("command").and_then(json::Value::as_str) != Some(command);
            places.extend(hooks.iter().enumerate().filter(|(_, hook)| theirs(hook)).map(|(h, _)| (g, h)));
        }
        Some(places)
    };
    let Some(before) = std::fs::read(path).ok().and_then(|bytes| String::from_utf8(bytes).ok()) else { return 0 };
    let Ok(Some(after)) = without_hook(&before, command) else { return 0 };
    match (places(&before), places(&after)) {
        (Some(before), Some(after)) => before.iter().zip(&after).filter(|(before, after)| before != after).count(),
        _ => 0,
    }
}

/// Writes `text` to `file` in one step, keeping its mode, or removes it if
/// there is none. A new file is the user's alone if `private`, as the
/// agents keep the files their hooks are in; else as the user's files are
/// made.
pub fn write(file: &Path, text: Option<String>, private: bool) -> Result<(), String> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let failed = |e: io::Error| e.to_string();
    let Some(text) = text else {
        return std::fs::remove_file(file).map_err(failed);
    };
    let kept = std::fs::metadata(file).ok().map(|meta| meta.permissions().mode() & 0o7777);
    let mode = kept.or(private.then_some(0o600));
    let name = file.file_name().ok_or_else(|| failed(io::ErrorKind::InvalidInput.into()))?;
    let temporary = file.with_file_name(format!(".{}.moonship", name.to_string_lossy()));
    let _ = std::fs::remove_file(&temporary);
    let mut out = std::fs::OpenOptions::new().write(true).create_new(true).mode(mode.unwrap_or(0o666)).open(&temporary).map_err(failed)?;
    out.write_all(text.as_bytes()).and_then(|()| out.sync_all()).map_err(failed)?;
    if let Some(mode) = mode {
        std::fs::set_permissions(&temporary, std::fs::Permissions::from_mode(mode)).map_err(failed)?;
    }
    std::fs::rename(&temporary, file).map_err(failed)
}

/// `text` with `command` among its SessionStart hooks, or `None` if it is
/// there already.
fn with_hook(text: &str, command: &str) -> Result<Option<String>, &'static str> {
    with_event(text, "SessionStart", command, None)
}

pub(crate) fn with_event(text: &str, event: &str, command: &str, matcher: Option<&str>) -> Result<Option<String>, &'static str> {
    let root = json::parse(text).ok_or("it is not JSON as RFC 8259 has it")?;
    let unit = unit(text);
    if !matches!(root.kind, json::Kind::Object(_)) {
        return Err("it does not hold an object");
    }
    let Some(hooks) = root.get("hooks") else {
        return Ok(Some(appended(text, &root, &unit, |at| format!("\"hooks\": {}", hooks_object(at, &unit, event, command, matcher)))));
    };
    if !matches!(hooks.kind, json::Kind::Object(_)) {
        return Err("its hooks are not an object");
    }
    let Some(starts) = hooks.get(event) else {
        return Ok(Some(appended(text, hooks, &unit, |at| format!("\"{event}\": {}", event_list(at, &unit, command, matcher)))));
    };
    if !matches!(starts.kind, json::Kind::Array(_)) {
        return Err(if event == "SessionStart" { "its SessionStart hooks are not a list" } else { "its event hooks are not a list" });
    }
    Ok(ours(&root, event, command).is_none().then(|| appended(text, starts, &unit, |at| group(at, &unit, command, matcher))))
}

/// `text` without `command`, wherever it is among its SessionStart hooks,
/// or `None` if it is not there. A list or an object left empty goes with
/// it, as the hook came with them.
fn without_hook(text: &str, command: &str) -> Result<Option<String>, &'static str> {
    without_event(text, "SessionStart", command)
}

pub(crate) fn without_event(text: &str, event: &str, command: &str) -> Result<Option<String>, &'static str> {
    let mut text = text.to_owned();
    let mut changed = false;
    loop {
        let root = json::parse(&text).ok_or("it is not JSON as RFC 8259 has it")?;
        let Some(levels) = ours(&root, event, command) else { return Ok(changed.then_some(text)) };
        // The highest of the hook's containers it alone fills, which goes.
        let mut level = levels.len() - 1;
        while level > 0 && children(levels[level].0).len() == 1 {
            level -= 1;
        }
        let (container, index) = levels[level];
        text.replace_range(place(container, index), "");
        changed = true;
    }
}

/// Where `command` is, if it is among the SessionStart hooks: each
/// container down to it, from the file's own object, and which of its
/// children leads there.
pub(crate) fn ours<'a>(root: &'a json::Value, event: &str, command: &str) -> Option<[(&'a json::Value, usize); 4]> {
    let place = |container: &json::Value, name: &str| match &container.kind {
        json::Kind::Object(members) => members.iter().position(|member| member.name == name),
        _ => None,
    };
    let hooks = root.get("hooks")?;
    let starts = hooks.get(event)?;
    let json::Kind::Array(groups) = &starts.kind else { return None };
    groups.iter().enumerate().find_map(|(g, group)| {
        let list = group.get("hooks")?;
        let json::Kind::Array(commands) = &list.kind else { return None };
        let c = commands.iter().position(|hook| hook.get("command").and_then(json::Value::as_str) == Some(command))?;
        Some([(root, place(root, "hooks")?), (hooks, place(hooks, event)?), (starts, g), (list, c)])
    })
}

/// The bytes that go with a child of `container`, the one at `index`, so that
/// the others stand as if it had never been there.
pub(crate) fn place(container: &json::Value, index: usize) -> std::ops::Range<usize> {
    let at = children(container);
    match (at.len(), index) {
        (1, _) => container.start + 1..container.end - 1,
        (n, i) if i + 1 == n => at[i - 1].1..at[i].1,
        (_, i) => at[i].0..at[i + 1].0,
    }
}

/// Where each child of an array or an object starts and ends: a member
/// from its name to the end of its value.
pub(crate) fn children(container: &json::Value) -> Vec<(usize, usize)> {
    match &container.kind {
        json::Kind::Array(elements) => elements.iter().map(|element| (element.start, element.end)).collect(),
        json::Kind::Object(members) => members.iter().map(|member| (member.start, member.value.end)).collect(),
        _ => Vec::new(),
    }
}

/// `text` with a child added after the last of `container`'s, on a line of
/// its own, indented as the children before it are, written by `render`
/// for that indentation.
pub(crate) fn appended(text: &str, container: &json::Value, unit: &str, render: impl Fn(&str) -> String) -> String {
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
pub(crate) fn indentation(text: &str, at: usize) -> &str {
    let line = text[..at].rfind('\n').map_or(0, |newline| newline + 1);
    let rest = &text[line..];
    &rest[..rest.len() - rest.trim_start_matches([' ', '\t']).len()]
}

/// One level of the file's indentation: that of its first indented line.
pub(crate) fn unit(text: &str) -> String {
    let first = text.lines().map(|line| indentation(line, line.len())).find(|indent| !indent.is_empty());
    first.unwrap_or("  ").to_owned()
}

/// A `"hooks"` object holding the SessionStart list, its first line at
/// indentation `at`.
fn hooks_object(at: &str, unit: &str, event: &str, command: &str, matcher: Option<&str>) -> String {
    format!("{{\n{at}{unit}\"{event}\": {}\n{at}}}", event_list(&format!("{at}{unit}"), unit, command, matcher))
}

/// A SessionStart list holding `command`'s hook alone.
fn event_list(at: &str, unit: &str, command: &str, matcher: Option<&str>) -> String {
    format!("[\n{at}{unit}{}\n{at}]", group(&format!("{at}{unit}"), unit, command, matcher))
}

/// A group of hooks holding `command`'s alone, as Claude Code and Codex
/// write them.
fn group(at: &str, unit: &str, command: &str, matcher: Option<&str>) -> String {
    let [one, two, three] = [1, 2, 3].map(|n| format!("{at}{}", unit.repeat(n)));
    let command = json::quoted(command);
    let filter = matcher.map(|s| format!("{one}\"matcher\": {},\n", json::quoted(s))).unwrap_or_default();
    format!("{{\n{filter}{one}\"hooks\": [\n{two}{{\n{three}\"type\": \"command\",\n{three}\"command\": {command},\n{three}\"timeout\": 5\n{two}}}\n{one}]\n{at}}}")
}

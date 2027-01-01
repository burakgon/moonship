//! A command hook that runs as each conversation of an agent starts, in
//! the JSON file where the agent reads its hooks: Claude Code's settings
//! and Codex's `hooks.json` hold them alike. Added and taken away as a
//! person would, every other byte of the file as it was.

use crate::json;
use crate::store::{New, Reason, Store};
use crate::sys::document::{self, Sibling};
use std::fs::File;
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Whether an agent runs a hook.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// No agent: no folder for the file.
    NotFound,
    NotInstalled,
    Installed,
    /// The file cannot be read, or is not JSON as Moonship reads it: why.
    Unreadable(String),
}

const NO_JSON: &str = "it is not valid JSON";

/// Whether the file at `path` runs `command` as a conversation starts.
pub fn state(path: &Path, command: &str) -> State {
    if !path.parent().is_some_and(Path::is_dir) {
        return State::NotFound;
    }
    match Store::new(path).read() {
        Ok(None) => State::NotInstalled,
        Err(trouble) => State::Unreadable(trouble.reason()),
        Ok(Some(bytes)) => match std::str::from_utf8(&bytes).ok().and_then(json::parse) {
            None => State::Unreadable(NO_JSON.into()),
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
    edit(path, |text| if install { with_hook(text, command) } else { without_hook(text, command) }.map_err(str::to_owned))
}

/// Changes the text of the file at `path`, which is another program's, as
/// `change` says: none where nothing of it is to change, and `{}` where there
/// is no such file yet. What is saved there meanwhile is what `change` gets
/// then, and a file that can only be read stays as it is.
pub fn edit(path: &Path, change: impl Fn(&str) -> Result<Option<String>, String>) -> Result<(), String> {
    let link = is_link(path);
    let root = |bytes: &[u8]| std::str::from_utf8(bytes).ok().and_then(json::parse).map(|root| children(&root).is_empty());
    let changed = Store::new(path).change_as(|bytes| root(bytes).is_some(), |held| {
        let text = held.map_or(Ok("{}"), |held| std::str::from_utf8(held).map_err(|_| Reason::from("it is not UTF-8")))?;
        let Some(mut changed) = change(text).map_err(Reason)? else { return Ok((New::Same, ())) };
        // A new file ends its last line, as an editor would.
        if held.is_none() {
            changed.push('\n');
        }
        // What holds nothing goes, unless it is kept elsewhere.
        let empty = !link && root(changed.as_bytes()) == Some(true);
        Ok((if empty { New::Gone } else { New::Bytes(changed.into_bytes()) }, ()))
    });
    changed.map_err(|Reason(why)| why)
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


/// How long another program may take from the moment it opens a file until it
/// has written into it.
const WRITING: Duration = Duration::from_millis(50);

/// The steps of `replace` between which another program may save the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// All is ready, and nothing was changed yet.
    Ready,
    /// The new file is there, and the one before is looked at once more.
    There,
}

/// Puts `text` in the place of `file`, for those that `mode` says, while that
/// reads as `before`, or makes it where that is none: whether it did. What
/// another program saves at this very moment is not written over, whether it
/// puts a file of its own there or writes into this one: the two files change
/// places in one step, and back again where the one that came out is not
/// `before`.
pub fn replace(file: &Path, before: Option<&str>, text: &str, mode: u32) -> io::Result<bool> {
    replace_while(file, before, text, mode, |new, name| new.swap(name), |_| ())
}

fn replace_while(file: &Path, before: Option<&str>, text: &str, mode: u32, swap: impl Fn(&mut Sibling, &str) -> io::Result<()>, mut at: impl FnMut(Step)) -> io::Result<bool> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let nowhere = || io::Error::from(io::ErrorKind::InvalidInput);
    let name = file.file_name().and_then(|name| name.to_str()).ok_or_else(nowhere)?;
    let folder = File::open(file.parent().ok_or_else(nowhere)?)?;
    let reads = |mut file: &File, text: &str| {
        let mut now = Vec::new();
        file.rewind().and_then(|()| file.read_to_end(&mut now)).is_ok() && now == text.as_bytes()
    };
    // Gone with whatever goes wrong, and its owner's alone until it is whole.
    let mut new = Sibling::new(&folder)?;
    new.file().write_all(text.as_bytes())?;
    new.file().set_permissions(std::fs::Permissions::from_mode(mode))?;
    new.file().sync_all()?;
    let Some(before) = before else {
        at(Step::Ready);
        return match new.publish(name) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(false),
            made => made.map(|()| true),
        };
    };
    let old = match document::read(&folder, name) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        old => old?,
    };
    let is_there = |file: &File| document::read(&folder, name).and_then(|now| Ok((now.metadata()?, file.metadata()?))).is_ok_and(|(now, file)| (now.dev(), now.ino()) == (file.dev(), file.ino()));
    if !reads(&old, before) {
        return Ok(false);
    }
    at(Step::Ready);
    if let Err(error) = swap(&mut new, name) {
        // A file system that knows no such step, as one over a network: as
        // near to it as can be.
        const NONE: [i32; 3] = if cfg!(target_os = "macos") { [22, 45, 78] } else { [22, 38, 95] };
        return match error.raw_os_error() {
            Some(code) if NONE.contains(&code) => Ok(is_there(&old) && reads(&old, before) && new.over(name).map(|()| true)?),
            _ if error.kind() == io::ErrorKind::NotFound => Ok(false),
            _ => Err(error),
        };
    }
    let as_it_was = |new: &Sibling| new.matches(&old) && reads(&old, before);
    if as_it_was(&new) {
        // One that had it open may write into it still.
        at(Step::There);
        std::thread::sleep(WRITING);
        if as_it_was(&new) {
            return new.discard(&old).map(|()| true);
        }
    }
    // What was saved meanwhile goes back to its place, where nothing newer
    // came there since.
    let is_ours = |new: &Sibling| reads(new.file(), text);
    if is_there(new.file()) && is_ours(&new) {
        swap(&mut new, name)?;
        if !(new.matches(new.file()) && is_ours(&new)) {
            swap(&mut new, name)?;
        }
    }
    Ok(false)
}

/// `text` with `command` among its SessionStart hooks, or `None` if it is
/// there already.
fn with_hook(text: &str, command: &str) -> Result<Option<String>, &'static str> {
    with_event(text, "SessionStart", command, None)
}

pub(crate) fn with_event(text: &str, event: &str, command: &str, matcher: Option<&str>) -> Result<Option<String>, &'static str> {
    let root = json::parse(text).ok_or("it is not valid JSON")?;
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
        let root = json::parse(&text).ok_or("it is not valid JSON")?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn folder() -> PathBuf {
        let mut seed = [0; 8];
        crate::sys::random(&mut seed).unwrap();
        let folder = std::env::temp_dir().join(format!("moonship-hooks-{:016x}", u64::from_le_bytes(seed)));
        std::fs::create_dir(&folder).unwrap();
        folder
    }

    /// A person's key may be in what was to be written.
    #[test]
    fn a_write_that_fails_leaves_nothing_beside_the_file() {
        const NAME: &str = "hooks::tests::a_write_that_fails_leaves_nothing_beside_the_file";
        let text = "value-one ".repeat(10_000);
        if let Some(file) = std::env::var_os("MOONSHIP_TEST_FULL").map(PathBuf::from) {
            assert!(replace(&file, Some("before"), &text, 0o600).is_err());
            assert!(replace(&file.with_file_name("new.json"), None, &text, 0o600).is_err());
            return;
        }
        let folder = folder();
        let file = folder.join("list.json");
        std::fs::write(&file, "before").unwrap();
        // No file grows over some kilobytes, as on a disk that is full.
        let limited = "trap '' XFSZ; ulimit -f 16; exec \"$0\" --exact \"$1\"";
        let out = std::process::Command::new("/bin/sh").args(["-c", limited]).arg(std::env::current_exe().unwrap()).arg(NAME).env("MOONSHIP_TEST_FULL", &file).output().unwrap();
        assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "before");
        assert_eq!(std::fs::read_dir(&folder).unwrap().map(|entry| entry.unwrap().file_name()).collect::<Vec<_>>(), ["list.json"]);
        // Nor where the last step fails: nothing takes the place of a folder.
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        assert!(!replace(&file, None, &text, 0o600).unwrap());
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// Where it cannot be read, or not be written: the reason alone, and the
    /// file is as it was.
    #[test]
    fn a_hook_goes_into_a_file_that_may_be_changed_and_reads_and_into_no_other() {
        crate::alone::alone(|dir| {
            let file = dir.join("settings.json");
            let may = |mode| std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
            let changes = |install| change(&file, "moonship hook", install);
            let is = || state(&file, "moonship hook");
            assert_eq!((is(), changes(false)), (State::NotInstalled, Ok(())));
            changes(true).unwrap();
            assert_eq!((is(), file.metadata().unwrap().permissions().mode() & 0o777), (State::Installed, 0o600));
            let with = std::fs::read(&file).unwrap();
            may(0o444);
            assert_eq!(changes(false), Err("it can only be read".into()));
            may(0);
            assert_eq!((changes(false), is()), (Err("Permission denied".into()), State::Unreadable("Permission denied".into())));
            may(0o644);
            assert_eq!(std::fs::read(&file).unwrap(), with);
            // It came with the hook, and goes with it.
            changes(false).unwrap();
            assert!(!file.exists());
            for (odd, why) in [(&b"{"[..], NO_JSON), (b"\xff", "it is not UTF-8")] {
                std::fs::write(&file, odd).unwrap();
                assert_eq!(changes(true), Err(why.into()));
                assert_eq!((std::fs::read(&file).unwrap().as_slice(), is()), (odd, State::Unreadable(NO_JSON.into())));
            }
            std::fs::remove_file(&file).unwrap();
            // A link to a folder of the person's own stays one; and one to a
            // disk that is away is no file that is not there yet.
            std::fs::create_dir(dir.join("dotfiles")).unwrap();
            std::os::unix::fs::symlink(dir.join("dotfiles/claude.json"), &file).unwrap();
            let why = "it leads to a file that is not there now";
            assert_eq!((changes(true), is()), (Err(why.into()), State::Unreadable(why.into())));
            std::fs::write(dir.join("dotfiles/claude.json"), "{}").unwrap();
            changes(true).unwrap();
            changes(false).unwrap();
            assert!(is_link(&file) && std::fs::read(&file).unwrap() == b"{}");
        });
    }

    /// An editor saves the file while Moonship changes it.
    #[test]
    fn what_is_saved_while_a_hook_is_put_in_or_taken_out_is_kept() {
        crate::alone::alone(|dir| {
            let file = dir.join("settings.json");
            for install in [true, false] {
                std::fs::write(&file, r#"{"model": "one"}"#).unwrap();
                if !install {
                    change(&file, "moonship hook", true).unwrap();
                }
                let saves = std::cell::Cell::new(true);
                edit(&file, |text| {
                    if saves.take() {
                        std::fs::write(&file, text.replace("one", "two")).unwrap();
                    }
                    Ok(if install { with_hook(text, "moonship hook") } else { without_hook(text, "moonship hook") }?)
                })
                .unwrap();
                assert_eq!(state(&file, "moonship hook") == State::Installed, install);
                assert!(std::fs::read_to_string(&file).unwrap().contains(r#""model": "two""#));
            }
        });
    }

    #[test]
    fn a_hook_that_goes_in_or_out_leaves_the_file_whole_wherever_that_ends() {
        const MINE: &str = "{\n  \"model\": \"fable\"\n}\n";
        crate::alone::at_every_step(
            |dir| std::fs::write(dir.join("settings.json"), MINE).unwrap(),
            |dir| {
                let _ = change(&dir.join("settings.json"), "moonship hook", true);
                let _ = change(&dir.join("settings.json"), "moonship hook", false);
            },
            |dir, how| {
                let file = dir.join("settings.json");
                let text = std::fs::read_to_string(&file).unwrap();
                assert!(text == MINE || state(&file, "moonship hook") == State::Installed && text.contains("\"model\": \"fable\""), "{how}: {text}");
                change(&file, "moonship hook", false).unwrap();
                assert_eq!(std::fs::read_to_string(&file).unwrap(), MINE, "{how}");
            },
        );
    }

    /// How another program saves a file: by one of its own in its place, or by
    /// writing into it, opened as it does that or already before.
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Saves {
        Renamed,
        InPlace,
        HeldOpen,
    }

    #[test]
    fn a_save_at_the_same_moment_is_never_written_over() {
        let folder = folder();
        let file = folder.join("list.json");
        let now = || (std::fs::read_to_string(&file).ok(), std::fs::metadata(&file).map_or(0, |meta| meta.permissions().mode() & 0o777));
        let put = |text: &str, mode: u32| {
            let _ = std::fs::remove_file(&file);
            std::fs::write(&file, text).unwrap();
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        let alone = || assert_eq!(std::fs::read_dir(&folder).unwrap().map(|entry| entry.unwrap().file_name()).filter(|name| name != "list.json").count(), 0);
        // On a file system that swaps two files, and on one that does not.
        type Swap = fn(&mut Sibling, &str) -> io::Result<()>;
        let swaps: Swap = |new, name| new.swap(name);
        let none: Swap = |_, _| Err(io::Error::from_raw_os_error(22));
        for swap in [swaps, none] {
            put("before", 0o644);
            assert!(replace_while(&file, Some("before"), "after", 0o600, swap, |_| ()).unwrap());
            assert_eq!(now(), (Some("after".into()), 0o600));
            alone();
            // It is not as it was looked at, or is not there any more.
            assert!(!replace_while(&file, Some("before"), "later", 0o600, swap, |_| ()).unwrap());
            assert_eq!(now().0.as_deref(), Some("after"));
            std::fs::remove_file(&file).unwrap();
            assert!(!replace_while(&file, Some("after"), "later", 0o600, swap, |_| ()).unwrap());
            put("before", 0o644);
            assert!(!replace_while(&file, Some("before"), "after", 0o600, swap, |_| std::fs::remove_file(&file).unwrap()).unwrap());
            assert!(!file.exists());
            alone();
            for (saves, step) in [(Saves::Renamed, Step::Ready), (Saves::InPlace, Step::Ready), (Saves::HeldOpen, Step::Ready), (Saves::HeldOpen, Step::There), (Saves::Renamed, Step::There), (Saves::InPlace, Step::There)] {
                put("before", 0o644);
                let mut held = std::fs::OpenOptions::new().write(true).open(&file).unwrap();
                let mut saved = false;
                let save = |at: Step| {
                    if at != step {
                        return;
                    }
                    saved = true;
                    match saves {
                        Saves::Renamed => {
                            let theirs = folder.join("theirs");
                            std::fs::write(&theirs, "what they saved").unwrap();
                            std::fs::rename(theirs, &file).unwrap();
                        }
                        Saves::InPlace => std::fs::write(&file, "what they saved").unwrap(),
                        Saves::HeldOpen => held.write_all(b"what they saved").unwrap(),
                    }
                };
                let did = replace_while(&file, Some("before"), "after", 0o600, swap, save).unwrap();
                if !saved {
                    // Without the swap there is no second look.
                    assert!(did && step == Step::There, "{saves:?} {step:?}");
                    continue;
                }
                // Saved over the new one, it is a save after it.
                assert_eq!(did, step == Step::There && saves != Saves::HeldOpen, "{saves:?} {step:?}");
                assert_eq!(now().0.as_deref(), Some("what they saved"), "{saves:?} {step:?}");
                alone();
            }
        }
        // One that another program is about to write into, emptied for that.
        put("", 0o644);
        let mut held = std::fs::OpenOptions::new().write(true).open(&file).unwrap();
        let writes = |at: Step| {
            if at == Step::There {
                held.write_all(b"what they saved").unwrap();
            }
        };
        assert!(!replace_while(&file, Some(""), "after", 0o600, swaps, writes).unwrap());
        assert_eq!(now(), (Some("what they saved".into()), 0o644));
        // And one that is not there yet.
        std::fs::remove_file(&file).unwrap();
        assert!(!replace_while(&file, None, "after", 0o600, swaps, |_| std::fs::write(&file, "theirs").unwrap()).unwrap());
        assert_eq!(now().0.as_deref(), Some("theirs"));
        std::fs::remove_file(&file).unwrap();
        assert!(replace(&file, None, "after", 0o640).unwrap());
        assert_eq!(now(), (Some("after".into()), 0o640));
        alone();
        std::fs::remove_dir_all(folder).unwrap();
    }
}

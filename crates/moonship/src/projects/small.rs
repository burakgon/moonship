//! The small files beside the list of projects: what projects start with, their
//! setups and actions, their settings, and which agents were given one task.
//! Windows, commands, chats and the Core change them, each in a process of its
//! own, so each is changed in the one way there is ([`crate::store`]).
//!
//! One that does not read shows as nothing, and is never written over. Where
//! nothing of it reads and never will, the next Core begins it anew and keeps it
//! beside ([`mend`]): what goes by it was refused for as long as it stood there.
//! What a later Moonship keeps in one stays as that wrote it while this one
//! changes something else: an earlier one works beside a later one more often
//! than it seems, as a command found first in PATH, or after going back a version.

use super::repositories::follow;
use super::{abreast, actions, pulls, settings, setup, started};
use crate::json::{self, Kind, Value, quoted};
use crate::notifications;
use crate::store::{New, Store, Trouble, Why};
use std::cell::RefCell;
use std::mem::discriminant;
use std::path::Path;

/// The most one of them holds.
pub(super) const MOST: usize = 4 << 20;
/// The version all of them are of.
const VERSION: f64 = 1.;
const NOWHERE: &str = "Moonship cannot keep settings on this computer.";
pub(super) const NOT_OURS: &str = "it is not what Moonship writes there";
const LATER: &str = "a newer Moonship wrote it";

/// A folder that moved, from where to where: what is kept by its name, or by
/// that of a folder in it, goes along.
pub(super) type Moved<'a> = Option<(&'a str, &'a str)>;

/// The one whose name ends with `ending`.
pub(super) fn store(ending: &str) -> Option<Store> {
    let mut name = crate::restore::path()?.into_os_string();
    name.push(ending);
    Some(Store::new(name).at_most(MOST as u64))
}

/// What it says, for a list or a start: nothing where there is none, or where
/// it does not read.
pub(super) fn load(ending: &str) -> String {
    store(ending).and_then(|store| held(&store).ok().flatten()).unwrap_or_default()
}

/// The same, or why this version cannot tell or change it.
pub(super) fn read(ending: &str) -> Result<String, Trouble> {
    let Some(store) = store(ending) else { return Ok(String::new()) };
    let text = held(&store)?.unwrap_or_default();
    if is_later(&text) { Err(strange(store.path(), LATER)) } else { Ok(text) }
}

/// Changes it: `with` changes what `read` makes of it now, and what comes of
/// that is written as `text` has it. An error leaves it as it was.
pub(super) fn change<A: Clone + PartialEq, T>(
    ending: &str,
    moved: Moved,
    read: impl Fn(&str) -> A,
    text: impl Fn(&A) -> String,
    mut with: impl FnMut(&mut A) -> Result<T, String>,
) -> Result<T, String> {
    let store = store(ending).ok_or(NOWHERE)?;
    own(store.path())?;
    let meant = RefCell::new(None);
    store.change(
        |bytes| std::str::from_utf8(bytes).is_ok_and(|text| meant.borrow().as_ref() == Some(&read(text))),
        |held| {
            let old = text_of(store.path(), held)?;
            let was = read(old.as_deref().unwrap_or_default());
            let mut all = was.clone();
            let was = text(&was);
            if let Some(old) = &old {
                may_change(store.path(), old, &was)?;
            }
            let came = with(&mut all)?;
            let new = text(&all);
            if new == was {
                return Ok((New::Same, came));
            }
            // Where it would not read as it is meant with what this version does
            // not know, what is meant comes first.
            let whole = old.and_then(|old| with_unknown(&old, &was, &new, moved)).filter(|whole| read(whole) == all).unwrap_or(new);
            meant.replace(Some(all));
            Ok((New::Bytes(whole.into_bytes()), came))
        },
    )
}

/// What they are called behind the name of the tabs' own file, with the note of
/// each pull request that is there.
fn endings() -> Vec<String> {
    let its = crate::restore::path();
    let name = its.as_deref().and_then(Path::file_name).unwrap_or_default().to_string_lossy();
    let files = its.as_deref().and_then(Path::parent).and_then(|folder| std::fs::read_dir(folder).ok()).into_iter().flatten().flatten();
    let notes = files.filter_map(|file| Some(file.file_name().to_str()?.strip_prefix(&*name)?.to_owned())).filter(|ending| pulls::is_file(ending));
    [settings::FILE, abreast::FILE, actions::KEPT, setup::FILE, started::FILE].map(str::to_owned).into_iter().chain(notes).collect()
}

/// Begins each of them anew of which nothing reads, now or later, and keeps it
/// under another name. What a person is told of that, once.
pub(crate) fn mend() -> Option<notifications::New> {
    let (mut names, mut kept) = (Vec::new(), std::collections::BTreeSet::new());
    for store in endings().iter().filter_map(|ending| store(ending)) {
        match put_aside(&store) {
            Ok(None) => {}
            Ok(Some(aside)) => {
                names.push(store.path().file_name()?.to_string_lossy().into_owned());
                kept.insert(aside.extension()?.to_string_lossy().into_owned());
            }
            Err(why) => eprintln!("moonship: {why}"),
        }
    }
    let folder = crate::restore::path()?.parent().map(super::tools::tilde)?;
    let endings = kept.iter().map(|ending| format!(".{ending}")).collect::<Vec<_>>().join(", ");
    (!names.is_empty()).then(|| {
        let body = super::catalog::begun_empty(&folder, &names.join(", "), &endings);
        notifications::New::new(notifications::Kind::Failed, "What is kept of your projects was damaged").body(body).key("beside the projects damaged")
    })
}

fn put_aside(store: &Store) -> Result<Option<std::path::PathBuf>, String> {
    let damaged = |held: Result<Option<String>, Trouble>| held.is_err_and(|trouble| trouble.why == Why::Unread(NOT_OURS.into()));
    if !damaged(held(store)) {
        return Ok(None);
    }
    // A link stays, and what it leads to says nothing: one that led to nothing
    // would be taken for one to a disk that is away, and refused for good.
    let anew = || if store.path().is_symlink() { New::Bytes(b"{}\n".to_vec()) } else { New::Gone };
    store.change(|_| true, |bytes| Ok(if damaged(text_of(store.path(), bytes)) { (anew(), Some(store.aside()?)) } else { (New::Same, None) }))
}

/// What the folder `of`, which may be in one that moved, was called before.
fn before(of: &str, moved: Moved) -> String {
    let mut name = of.to_owned();
    if let Some((from, to)) = moved {
        follow(&mut name, to, from);
    }
    name
}

pub(super) fn strange(path: &Path, why: &str) -> Trouble {
    Trouble { path: path.to_owned(), why: Why::Unread(why.into()) }
}

/// It is the person's alone from then on. What another account put there is not
/// read: it says which commands run.
fn own(path: &Path) -> Result<(), Trouble> {
    use std::os::unix::fs::MetadataExt;
    super::catalog::close(path);
    match path.metadata() {
        Ok(meta) if meta.uid() != crate::sys::uid() => Err(strange(path, "it belongs to another account")),
        _ => Ok(()),
    }
}

fn held(store: &Store) -> Result<Option<String>, Trouble> {
    own(store.path())?;
    text_of(store.path(), store.read()?.as_deref())
}

/// None also of one that holds nothing at all: the power went off behind a
/// version that did not wait for the disk, and nothing in it can be lost.
fn text_of(path: &Path, held: Option<&[u8]>) -> Result<Option<String>, Trouble> {
    let Some(bytes) = held.filter(|bytes| bytes.iter().any(|byte| *byte != 0 && !byte.is_ascii_whitespace())) else { return Ok(None) };
    let text = std::str::from_utf8(bytes).ok().filter(|text| matches!(json::parse(text), Some(Value { kind: Kind::Object(_), .. })));
    text.map(|text| Some(text.to_owned())).ok_or_else(|| strange(path, NOT_OURS))
}

fn is_later(text: &str) -> bool {
    let version = json::parse(text).and_then(|all| all.get("version").and_then(|version| text[version.start..version.end].parse::<f64>().ok()));
    version.is_some_and(|version| version > VERSION)
}

/// Whether this version can change what says `old`: one of a later version has
/// another shape, and what stands where it expects something else would go.
fn may_change(path: &Path, old: &str, was: &str) -> Result<(), Trouble> {
    if is_later(old) {
        return Err(strange(path, LATER));
    }
    let (Some(old), Some(Value { kind: Kind::Object(known), .. })) = (json::parse(old), json::parse(was)) else { return Err(strange(path, NOT_OURS)) };
    let other = |member: &json::Member| old.get(&member.name).is_some_and(|value| discriminant(&value.kind) != discriminant(&member.value.kind));
    if known.iter().any(other) { Err(strange(path, NOT_OURS)) } else { Ok(()) }
}

/// What `new` says, and all of `old` that this version does not know: a member,
/// a row, a word. `was` is what this version would have written for `old`, so
/// what `new` says as `was` does is what nobody changed, and stays as it stands.
fn with_unknown(old: &str, was: &str, new: &str, moved: Moved) -> Option<String> {
    let values = [json::parse(old)?, json::parse(was)?, json::parse(new)?];
    let [old, was, new] = [(old, &values[0]), (was, &values[1]), (new, &values[2])].map(|(text, value)| Part { text, value });
    Some(joined(old, was, new, moved) + "\n")
}

/// A value, and the text it is in.
#[derive(Clone, Copy)]
struct Part<'a> {
    text: &'a str,
    value: &'a Value,
}

impl<'a> Part<'a> {
    fn at(self, value: &'a Value) -> Part<'a> {
        Part { value, ..self }
    }

    fn said(self) -> &'a str {
        &self.text[self.value.start..self.value.end]
    }

    fn get(self, name: &str) -> Option<Part<'a>> {
        self.value.get(name).map(|value| self.at(value))
    }

    /// What an entry of a list goes by: the first that it says, which is its
    /// name, its folder or its key in each of these files.
    fn mark(self) -> &'a str {
        match &self.value.kind {
            Kind::Object(members) => members.first().map_or("", |first| self.at(&first.value).said()),
            Kind::Array(all) => all.first().map_or("", |first| self.at(first).said()),
            _ => self.said(),
        }
    }

    fn entry(self, mark: &str) -> Option<Part<'a>> {
        let Kind::Array(all) = &self.value.kind else { return None };
        all.iter().map(|one| self.at(one)).find(|one| one.mark() == mark)
    }
}

fn joined(old: Part, was: Part, new: Part, moved: Moved) -> String {
    if was.said() == new.said() {
        return old.said().to_owned();
    }
    let of = |old: Option<Part>, was: Option<Part>, new: Part| match (old, was) {
        (Some(old), Some(was)) => joined(old, was, new, moved),
        _ => new.said().to_owned(),
    };
    match (&old.value.kind, &was.value.kind, &new.value.kind) {
        (Kind::Object(held), Kind::Object(_), Kind::Object(members)) => {
            let known = |name: &str| was.get(name).is_some() || new.get(name).is_some();
            let mut all: Vec<String> = Vec::new();
            for member in members {
                let name = if was.get(&member.name).is_some() { member.name.clone() } else { before(&member.name, moved) };
                all.push(format!("{}:{}", quoted(&member.name), of(old.get(&name), was.get(&name), new.at(&member.value))));
            }
            all.extend(held.iter().filter(|member| !known(&member.name)).map(|member| format!("{}:{}", quoted(&member.name), old.at(&member.value).said())));
            format!("{{{}}}", all.join(","))
        }
        (Kind::Array(held), Kind::Array(_), Kind::Array(entries)) => {
            let mut all: Vec<String> = entries.iter().map(|one| new.at(one)).map(|one| of(old.entry(one.mark()), was.entry(one.mark()), one)).collect();
            for (at, one) in held.iter().map(|one| old.at(one)).enumerate().filter(|(_, one)| was.entry(one.mark()).is_none() && new.entry(one.mark()).is_none()) {
                all.insert(at.min(all.len()), one.said().to_owned());
            }
            format!("[{}]", all.join(","))
        }
        _ => new.said().to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::reads_back::{apart, unread_for_a_moment};
    use std::collections::BTreeMap;

    /// A file like the real ones: a number for each project.
    fn rows(text: &str) -> BTreeMap<String, String> {
        let Some(value) = json::parse(text) else { return BTreeMap::new() };
        let Some(Value { kind: Kind::Object(members), .. }) = value.get("projects") else { return BTreeMap::new() };
        members.iter().filter_map(|member| Some((member.name.clone(), member.value.get("name")?.as_str()?.to_owned()))).collect()
    }

    fn text(all: &BTreeMap<String, String>) -> String {
        let rows: Vec<String> = all.iter().map(|(root, name)| format!(r#"{}:{{"name":{}}}"#, quoted(root), quoted(name))).collect();
        format!("{{\"version\":1,\"projects\":{{{}}}}}\n", rows.join(","))
    }

    fn named(root: &str, name: &str) -> Result<(), String> {
        change(".small", None, rows, text, |all| {
            all.insert(root.into(), name.into());
            Ok(())
        })
    }

    #[test]
    fn what_this_version_does_not_know_stays_wherever_it_stands() {
        let was = r#"{"version":1,"last":["a","b"],"projects":{"/w/a":{"name":"A","rows":[{"name":"x","on":false}]},"/w/b":{"name":"B","rows":[]}}}"#;
        let old = r#"{"version": 1, "new": {"x": [1, 2.50]}, "last": ["a", {"b": 1}, "b"], "projects": {"/w/a": {"name": "A", "when": "soon", "rows": [{"later": 1}, {"name": "x", "on": "asked", "by": "me"}]}, "/w/b": {"name": "B", "rows": []}, "/w/c": 7}}"#;
        let whole = |new: &str, moved: Moved| with_unknown(old, was, new, moved).unwrap();
        assert_eq!(whole(was, None), format!("{old}\n"), "where nothing changed it is as it was, to each space");
        // One word of one row is another: all else stands as before.
        let new = was.replace(r#""name":"B""#, r#""name":"Be""#);
        let said = whole(&new, None);
        for kept in [r#""new":{"x": [1, 2.50]}"#, r#""last":["a", {"b": 1}, "b"]"#, r#""/w/a":{"name": "A", "when": "soon", "rows": [{"later": 1}, {"name": "x", "on": "asked", "by": "me"}]}"#, r#""/w/b":{"name":"Be","rows":[]}"#, r#""/w/c":7"#] {
            assert!(said.contains(kept), "{kept}\n{said}");
        }
        // Inside of a list too: each entry keeps its own, in its place.
        let new = was.replace(r#"[{"name":"x","on":false}]"#, r#"[{"name":"x","on":true},{"name":"y","on":true}]"#);
        assert!(whole(&new, None).contains(r#""rows":[{"later": 1},{"name":"x","on":true,"by":"me"},{"name":"y","on":true}]"#), "{}", whole(&new, None));
        // What was taken away is gone, with all that was said of it.
        let new = was.replace(r#""/w/a":{"name":"A","rows":[{"name":"x","on":false}]},"#, "");
        assert!(!whole(&new, None).contains("soon") && whole(&new, None).contains(r#""/w/c":7"#));
        // And what moved took it along.
        let new = was.replace("/w/a", "/v/a");
        let said = whole(&new, Some(("/w", "/v")));
        assert!(said.contains(r#""/v/a":{"name": "A", "when": "soon""#) && !said.contains("/w/a"), "{said}");
        assert!(!whole(&new, None).contains("soon"));
    }

    /// What is not handed out now, or is another version's, is not damaged, and
    /// neither is what this one does not know in it.
    #[test]
    fn only_what_never_reads_begins_anew_and_it_is_kept() {
        apart(module_path!(), "only_what_never_reads_begins_anew_and_it_is_kept", |lab| {
            let file = lab.join("state/restore.actions");
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            assert!(mend().is_none(), "there is none");
            let damaged = [r#"{"version":1,"projects":{"/w/a""#, "[]", "\u{0}x", r#"{"version":1}{}"#];
            let others = ["", "\0\0\0\0", r#"{"version":1,"projects":{}}"#, r#"{"version":1,"projects":[],"new":{"x":1}}"#, r#"{"version":2,"projects":[]}"#, "{}"];
            for held in others {
                std::fs::write(&file, held).unwrap();
                assert!(mend().is_none() && std::fs::read_to_string(&file).unwrap() == held, "{held:?}");
            }
            for (n, held) in damaged.iter().enumerate() {
                std::fs::write(&file, held).unwrap();
                assert!(unread_for_a_moment(&file, mend).is_none() && std::fs::read_to_string(&file).unwrap() == *held, "{held:?}");
                let told = mend().unwrap();
                assert!(told.body.contains(&format!("There was no good copy of restore.actions, so it begins empty. The files as they were are kept there, with names that end in .aside-{}.", n + 1)), "{}", told.body);
                assert!(!file.exists() && std::fs::read_to_string(lab.join(format!("state/restore.actions.aside-{}", n + 1))).unwrap() == *held);
                assert!(mend().is_none(), "once");
            }
        });
    }

    /// A person keeps it in a folder of their own: a link to nothing is refused
    /// as one to a disk that is away, and nothing would be changed there again.
    #[test]
    fn one_that_a_link_leads_to_begins_anew_where_it_is() {
        apart(module_path!(), "one_that_a_link_leads_to_begins_anew_where_it_is", |lab| {
            let (file, theirs) = (lab.join("state/restore.actions"), lab.join("theirs/actions"));
            [&file, &theirs].iter().for_each(|path| std::fs::create_dir_all(path.parent().unwrap()).unwrap());
            std::fs::write(&theirs, "[]").unwrap();
            std::os::unix::fs::symlink(&theirs, &file).unwrap();
            assert!(mend().is_some() && mend().is_none(), "once");
            assert_eq!(std::fs::read_to_string(lab.join("theirs/actions.aside-1")).unwrap(), "[]");
            change(".actions", None, rows, text, |all| {
                all.insert("/w/a".into(), "A".into());
                Ok(())
            }).unwrap();
            assert!(file.is_symlink() && rows(&std::fs::read_to_string(&theirs).unwrap()).len() == 1);
        });
    }

    /// Each of these is refused with the reason, and stands as it was.
    #[test]
    fn what_this_version_cannot_read_is_not_written_over() {
        apart(module_path!(), "what_this_version_cannot_read_is_not_written_over", |lab| {
            let file = lab.join("state/restore.small");
            named("/w/a", "A").unwrap();
            let good = std::fs::read(&file).unwrap();
            assert!(unread_for_a_moment(&file, || named("/w/b", "B")).unwrap_err().contains("Cannot read"));
            assert_eq!(std::fs::read(&file).unwrap(), good);
            for (held, why) in [(r#"{"version":2,"projects":{}}"#, LATER), (r#"{"version":1,"projects":[]}"#, NOT_OURS), (r#"{"version":1,"projects":{"/w/a""#, NOT_OURS), ("[]", NOT_OURS)] {
                std::fs::write(&file, held).unwrap();
                let said = named("/w/b", "B").unwrap_err();
                assert!(said.contains(why) && said.ends_with("Nothing was changed.") && std::fs::read_to_string(&file).unwrap() == held, "{held}: {said}");
            }
            assert!(read(".small").is_err() && load(".small").is_empty());
            // What is there and holds nothing is none.
            for held in ["", "\n", "\0\0\0\0"] {
                std::fs::write(&file, held).unwrap();
                named("/w/b", "B").unwrap();
                assert_eq!(rows(&load(".small")).len(), 1, "{held:?}");
            }
            // Nothing changed writes nothing, also where there is no file.
            std::fs::remove_file(&file).unwrap();
            change(".small", None, rows, text, |_| Ok(())).unwrap();
            assert!(!file.exists());
        });
    }

    /// As one that came out of a backup.
    #[test]
    fn one_that_others_may_read_is_the_persons_alone_again() {
        apart(module_path!(), "one_that_others_may_read_is_the_persons_alone_again", |lab| {
            use std::os::unix::fs::PermissionsExt;
            let file = lab.join("state/restore.small");
            named("/w/a", "A").unwrap();
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
            assert_eq!(rows(&load(".small")).len(), 1);
            assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        });
    }
}

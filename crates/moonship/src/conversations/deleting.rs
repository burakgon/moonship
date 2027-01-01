//! A conversation deleted for good. What is of it alone goes to the Trash of
//! the computer it is on: the file its agent keeps it in, what that keeps
//! beside it under its name, and Moonship's own record of it where it was a
//! chat here, with the files of that. The folder it worked in stays as it is,
//! and so does every other conversation.
use super::look::record;
use super::{Conversation, Elsewhere, find_in, home_of, journals, moved, others_by_that_name, places, title};
use crate::chat::{journal, left};
use std::path::{Path, PathBuf};

/// Why one that is open here is not deleted: its program would write it anew.
pub const OPEN: &str = "This conversation is open in a tab. Close that first.";

/// Why one is not that a program outside Moonship has.
pub const RUNNING: &str = "This conversation is running outside Moonship. Delete it once it has ended there.";

/// Why one is not that more than one account has, as a copy that a person made
/// of its file has its name: `accounts` have it, by the profile each goes on
/// through.
pub fn whose(accounts: &[String]) -> String {
    let named: Vec<String> = accounts.iter().map(|profile| if profile.is_empty() { "through \"\"".to_owned() } else { format!("through {profile}") }).collect();
    format!("More than one account has this conversation. Say whose goes, after its id: {}.", named.join(" or "))
}

/// Why one is not whose agent keeps every one in one file.
pub fn shared(agent: &str) -> String {
    format!("{} keeps all its conversations in one file, so Moonship cannot delete one of them.", title(agent))
}

/// Deletes `c`, which no program has open, by `trash`, which moves a file or a
/// folder to the Trash. Where its own record cannot go there, nothing is
/// changed; else what could not go after it is told. Of the chats here `theirs`
/// have the conversation of another account that is called the same.
pub fn delete(c: &Conversation, others: &[Elsewhere], theirs: &[&str], trash: impl Fn(&Path) -> Result<(), String>) -> Result<Vec<PathBuf>, String> {
    let main = record(c).ok_or_else(|| shared(c.agent))?;
    // What it was before it went on in another folder is listed no more, but
    // is there still: its words are this conversation's too.
    let mut was = moved::was(c.agent, &c.id);
    let mut records = vec![(c.id.clone(), main.to_owned())];
    for id in &was {
        records.extend(earlier(c, id, others)?.map(|before| (id.clone(), before.file)));
    }
    // So are those that were gone back in until it was this one, but for one
    // that is a conversation of its own by now.
    let mut next = [&[c.id.clone()][..], &was[..]].concat();
    while let Some(now) = next.pop() {
        for id in left::went_on_as(c.agent, &now) {
            let Some(before) = earlier(c, &id, others)?.filter(|before| !was.contains(&id) && !before.running && left::goes_on(c.agent, &id, before.used).is_some()) else { continue };
            records.push((id.clone(), before.file));
            was.push(id.clone());
            next.push(id);
        }
    }
    // Whose a chat is nothing says once it is closed: by a name that another
    // account has too it may be of that one's, and stays.
    let home = home_of(c, others);
    let shared = |id: &String| home.as_deref().is_some_and(|own| !others_by_that_name(c.agent, id, own, others).is_empty());
    let (both, own): (Vec<String>, Vec<String>) = [&[c.id.clone()][..], &was[..]].concat().into_iter().partition(shared);
    let of = |ids: &[String]| if c.only_here() { journals::others(c) } else { journals::with(c.agent, ids, |_| true) };
    let chats = of(&own);
    if chats.iter().chain(&of(&both)).any(|(chat, _)| !theirs.contains(&chat.as_str()) && journal::held(chat)) {
        return Err(RUNNING.into());
    }
    let left = throw_away(if c.only_here() { "" } else { c.agent }, &records, &chats, trash)?;
    if both.is_empty() {
        moved::forget(c.agent, &c.id);
    }
    Ok(left)
}

/// Has `records` go to the Trash, each a conversation of `agent` by its name
/// there, or a chat of none, and those `chats` with their journals: the first
/// one first, and where that cannot, nothing else.
fn throw_away(agent: &str, records: &[(String, PathBuf)], chats: &[(String, PathBuf)], trash: impl Fn(&Path) -> Result<(), String>) -> Result<Vec<PathBuf>, String> {
    let mut all: Vec<PathBuf> = records.iter().flat_map(|(id, path)| [vec![path.clone()], beside(agent, id, path)].concat()).collect();
    all.extend(chats.iter().flat_map(|(_, path)| [path.clone(), path.with_extension("")]));
    let mut all = all.into_iter();
    let Some(first) = all.next() else { return Ok(Vec::new()) };
    let own = if agent.is_empty() { records } else { &[] };
    // They are in repositories a journal names: while that can be read.
    let kept_there: Vec<_> = own.iter().chain(chats).map(|(chat, path)| (chat, journal::repositories(path))).collect();
    trash(&first).map_err(|why| format!("It could not be moved to the Trash: {why}."))?;
    for (chat, repositories) in kept_there {
        journal::forget_checkpoints(chat, &repositories);
    }
    Ok(all.filter(|path| path.symlink_metadata().is_ok() && trash(path).is_err()).collect())
}

/// What is kept beside the record `path` of the conversation `id`, and of it
/// alone: the folder of its name, where Claude Code has its sub-agents and what
/// its tools gave back, and a chat its pictures; the files as Claude Code found
/// them, kept to go back to; and the further records Codex begins as one goes
/// back in it.
fn beside(agent: &str, id: &str, path: &Path) -> Vec<PathBuf> {
    let mut all = vec![path.with_extension("")];
    let above = |folders: usize| path.ancestors().nth(folders);
    match agent {
        "claude" => all.extend(above(3).zip(path.file_stem()).map(|(home, id)| home.join("file-history").join(id))),
        "codex" => {
            let records = above(5).zip(crate::codex::begun(id)).map(|(home, at)| crate::codex::records(home, at));
            all.extend(records.into_iter().flatten().filter(|(of, record)| of == id && record != path).map(|(_, record)| record));
        }
        _ => {}
    }
    all
}

/// What `c` was as `id`, in the same folder of its agent: why, where that is
/// not known now. It would come back once `c` is gone.
fn earlier(c: &Conversation, id: &str, others: &[Elsewhere]) -> Result<Option<Conversation>, String> {
    let place = places(others).into_iter().find(|(agent, _, profile)| agent.name == c.agent && *profile == c.profile);
    let Some((agent, Some(home), profile)) = place else { return Ok(None) };
    Ok(find_in(agent, &home, &profile, id)?.filter(|found| found.file != c.file))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const ONE: &str = "019d2a6b-1c00-7a2e-8d3b-0e1f2a3b4c5d";
    const TWO: &str = "019d2a6b-1c01-7a2e-8d3b-0e1f2a3b4c5d";

    /// A made-up folder, gone with the test, and a trash in it.
    struct Home(PathBuf);

    impl Home {
        fn new(name: &str) -> Home {
            let home = std::env::temp_dir().join(format!("ms-deleting-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&home);
            fs::create_dir_all(home.join("trash")).unwrap();
            Home(home)
        }

        fn write(&self, path: &str) -> PathBuf {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "{}\n").unwrap();
            path
        }

        /// As a Trash does it: a name that is taken there gets a number.
        fn trash(&self, path: &Path) -> Result<(), String> {
            let name = path.file_name().unwrap().to_str().unwrap();
            let names = std::iter::once(name.to_owned()).chain((2..9).map(|n| format!("{name} {n}")));
            let to = names.map(|name| self.0.join("trash").join(name)).find(|to| !to.exists()).unwrap();
            fs::rename(path, to).map_err(|e| e.to_string())
        }

        fn trashed(&self) -> Vec<String> {
            let mut all: Vec<String> = fs::read_dir(self.0.join("trash")).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
            all.sort();
            all
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn what_is_of_one_alone_goes_to_the_trash_and_nothing_of_another() {
        let home = Home::new("claude");
        let one = home.write(&format!("claude/projects/-w-orbit/{ONE}.jsonl"));
        home.write(&format!("claude/projects/-w-orbit/{ONE}/subagents/agent-a1.jsonl"));
        let two = home.write(&format!("claude/projects/-w-orbit/{TWO}.jsonl"));
        let sub = home.write(&format!("claude/projects/-w-orbit/{TWO}/tool-results/b1.txt"));
        home.write(&format!("claude/file-history/{ONE}/0a1b@v1"));
        let before = home.write(&format!("claude/file-history/{TWO}/0a1b@v1"));
        // Its chat here, with a picture, and one of another conversation.
        let chat = home.write("chats/00112233445566778899aabbccddeeff.jsonl");
        home.write("chats/00112233445566778899aabbccddeeff/shot.png");
        let other = home.write("chats/ffeeddccbbaa99887766554433221100.jsonl");
        let chats = [("00112233445566778899aabbccddeeff".to_owned(), chat)];
        assert_eq!(throw_away("claude", &[(ONE.into(), one)], &chats, |path| home.trash(path)), Ok(vec![]));
        // The folder of what its tools gave back and that of the files as it
        // found them have one name.
        assert_eq!(home.trashed(), ["00112233445566778899aabbccddeeff", "00112233445566778899aabbccddeeff.jsonl", ONE, &format!("{ONE} 2"), &format!("{ONE}.jsonl")]);
        assert!([&two, &sub, &before, &other].iter().all(|path| path.exists()));
        assert!(!home.0.join("claude/projects/-w-orbit").join(ONE).exists());
    }

    #[test]
    fn the_further_records_of_one_that_codex_went_back_in_go_with_it() {
        let home = Home::new("codex");
        let at = crate::codex::begun(ONE).unwrap() / 86_400_000;
        let (year, month, day) = crate::crash::civil(at);
        let folder = format!("codex/sessions/{year:04}/{month:02}/{day:02}");
        let one = home.write(&format!("{folder}/rollout-2026-12-17T20-43-40-{ONE}.jsonl"));
        home.write(&format!("{folder}/rollout-2026-12-17T21-10-02-{ONE}-1.jsonl"));
        let two = home.write(&format!("{folder}/rollout-2026-12-17T20-43-41-{TWO}.jsonl"));
        assert_eq!(throw_away("codex", &[(ONE.into(), one)], &[], |path| home.trash(path)), Ok(vec![]));
        assert_eq!(home.trashed(), [format!("rollout-2026-12-17T20-43-40-{ONE}.jsonl"), format!("rollout-2026-12-17T21-10-02-{ONE}-1.jsonl")]);
        assert!(two.exists());
    }

    #[test]
    fn where_its_record_cannot_go_nothing_does_and_what_stays_after_it_is_told() {
        let home = Home::new("refused");
        let one = home.write(&format!("claude/projects/-w-orbit/{ONE}.jsonl"));
        let beside = home.write(&format!("claude/projects/-w-orbit/{ONE}/subagents/agent-a1.jsonl"));
        let records = [(ONE.to_owned(), one.clone())];
        let refused = throw_away("claude", &records, &[], |_| Err("the Trash is full".into()));
        assert_eq!(refused, Err("It could not be moved to the Trash: the Trash is full.".into()));
        assert!(one.exists() && beside.exists() && home.trashed().is_empty());
        let left = throw_away("claude", &records, &[], |path| if path == one { home.trash(path) } else { Err("no".into()) });
        assert_eq!(left, Ok(vec![one.with_extension("")]));
        assert!(!one.exists() && beside.exists());
    }
}

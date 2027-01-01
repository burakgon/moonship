//! Whose word the name of a workspace is. One that a person gave says which
//! work it is wherever that is listed. The first words of a task, which name a
//! workspace where nobody did, only stand in until its conversation has a
//! title of its own.
use super::super::names::{first_line, unquoted};
use super::*;
use crate::review::workspaces::slug;

/// `title` without the number that tells it from others of its name.
fn bare(title: &str) -> &str {
    title.rsplit_once(' ').filter(|(_, n)| n.parse::<u32>().is_ok()).map_or(title, |(bare, _)| bare)
}

/// Whether `title` is what new work is called by itself, for the task that
/// begins it.
fn from_task(title: &str, task: Option<&str>) -> bool {
    task.map(first_line).is_some_and(|first| title == first || bare(title) == first)
}

/// Whether a person named `w`, of which an earlier version kept only the name
/// it has: that is not how the words of a task are cut, or the folder that was
/// made for the work by its name has another, as it was named anew since.
fn looks_given(w: &Workspace) -> bool {
    let cut = |title: &str| title == first_line(title);
    let made = || slug(&w.title);
    !w.title.is_empty()
        && (!cut(&w.title) && !cut(bare(&w.title)) || !w.additional && !Path::new(&w.folder).iter().any(|part| part.to_str() == Some(&made())))
}

impl Data {
    /// Says of `id` that a person named it.
    pub(super) fn give(&mut self, id: &str) {
        self.given.insert(id.to_owned());
    }

    /// A workspace that is gone has no name any more.
    pub(super) fn keep_given(&mut self) {
        let named: BTreeSet<&str> = self.workspaces.iter().filter(|w| !w.title.is_empty()).map(|w| w.id.as_str()).collect();
        self.given.retain(|id| named.contains(id.as_str()));
    }

    /// At the end of the names, where an earlier version reads nothing.
    pub(super) fn write_given(&self, w: &mut Writer) {
        w.u32(self.given.len() as u32);
        for id in &self.given {
            w.str(id);
        }
    }

    /// Reads what follows the names: the count of the bots, which is none
    /// since 0.17, and then this. A file an earlier version wrote last ends
    /// before it. Where it does not read it is guessed, and false is told.
    pub(super) fn read_given(&mut self, after: &[u8]) -> bool {
        let mut r = Reader(after);
        let mut told = || {
            let n = r.u32().filter(|&bots| bots == 0).and_then(|_| r.u32())? as usize;
            let id = |r: &mut Reader<'_>| r.str().filter(|id| super::super::valid_id(id));
            (n <= MAX_WORKSPACES).then(|| (0..n).map(|_| id(&mut r)).collect::<Option<BTreeSet<_>>>())?
        };
        let told = told();
        let right = if told.is_some() { !zeros(r.0) } else { Reader(after).u32() != Some(0) || after.len() == 4 };
        self.given = told.unwrap_or_else(|| self.workspaces.iter().filter(|w| looks_given(w)).map(|w| w.id.clone()).collect());
        self.keep_given();
        self.unquote();
        right
    }

    /// Until 0.55 a name that the words of a task made had also a quote that
    /// opens in it and closes in what was cut off. Not where another has the
    /// name without it.
    fn unquote(&mut self) {
        for at in 0..self.workspaces.len() {
            let w = &self.workspaces[at];
            let title = unquoted(&w.title);
            let used = || self.workspaces.iter().any(|other| other.folder == w.folder && other.title.to_lowercase() == title.to_lowercase());
            if title != w.title && !title.is_empty() && !self.given.contains(&w.id) && !used() {
                self.workspaces[at].title = title;
            }
        }
    }
}

impl Snapshot {
    /// The part of a private reply that says it.
    pub(super) fn write_named(&self, w: &mut Writer) {
        let ids: Vec<&str> = self.named.iter().map(String::as_str).collect();
        w.u32(NAMED.into()).bytes(ids.join(" ").as_bytes());
    }

    pub(super) fn read_named(section: &[u8]) -> BTreeSet<String> {
        let ids = std::str::from_utf8(section).unwrap_or_default().split(' ');
        ids.filter(|id| super::super::valid_id(id)).map(str::to_owned).collect()
    }

    /// What the list of a workspace says of it (0.50).
    pub(super) fn named_flag(&self, id: &str) -> &'static str {
        if self.titles && self.named.contains(id) { r#","named":true"# } else { "" }
    }
}

impl Catalog {
    /// Workspace `id` began as `title` with `task`: remembers where that is
    /// the name a person typed. Where it cannot be kept it is taken for one
    /// that came by itself, and nothing of the start fails.
    pub fn began_as(&mut self, id: &str, title: &str, task: Option<&str>) {
        if title.is_empty() || from_task(title, task) || !self.data.workspaces.iter().any(|w| w.id == id) {
            return;
        }
        let mut data = self.data.clone();
        data.give(id);
        let _ = self.save(data);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace(id: char, folder: &str, title: &str) -> Workspace {
        Workspace { id: id.to_string().repeat(32), folder: folder.into(), title: title.into(), additional: false, temp: false }
    }

    fn beside(id: char, folder: &str, title: &str) -> Workspace {
        Workspace { additional: true, ..workspace(id, folder, title) }
    }

    #[test]
    fn a_name_that_the_words_of_the_task_made_is_none_that_a_person_gave() {
        let task = "Add offline reading to notes. It has to work on a train.";
        for by_itself in ["Add offline reading to notes", "Add offline reading to notes 2", "Add offline reading to notes 41"] {
            assert!(from_task(by_itself, Some(task)), "{by_itself}");
        }
        for typed in ["Offline", "Add offline reading to notes again", "2"] {
            assert!(!from_task(typed, Some(task)), "{typed}");
        }
        // Without a task there is nothing it could have come from.
        assert!(!from_task("Add offline reading to notes", None));
        assert!(from_task("Task", Some("...")));
    }

    #[test]
    fn a_quote_that_never_closes_leaves_the_names_that_nobody_gave() {
        let mut data = Data { workspaces: vec![beside('a', "/work/orbit", "\"Fix the login of"), beside('b', "/work/orbit", "\"Mine"), beside('c', "/work/orbit", "\"Two"), beside('d', "/work/orbit", "Two")], ..Data::default() };
        data.give(&"b".repeat(32));
        data.unquote();
        assert_eq!(data.workspaces.iter().map(|w| w.title.as_str()).collect::<Vec<_>>(), ["Fix the login of", "\"Mine", "\"Two", "Two"]);
    }

    #[test]
    fn a_file_of_before_says_by_the_folder_and_the_length_which_names_were_given() {
        let made = |title: &str| workspace('a', "/work/trees/orbit/login-redirect", title);
        assert!(!looks_given(&made("Login redirect")));
        assert!(!looks_given(&workspace('a', "/work/trees/orbit/login-redirect-2", "Login redirect 2")));
        // Named anew since.
        assert!(looks_given(&made("Sign in")));
        // In several repositories the work's folder is over the first of them.
        assert!(!looks_given(&workspace('a', "/work/trees/orbit/login-redirect/web", "Login redirect")));
        assert!(looks_given(&workspace('a', "/work/trees/orbit/login-redirect/web", "Sign in")));
        // Nothing made a name for a project's own folder.
        assert!(looks_given(&workspace('a', "/work/orbit", "My orbit")));
        assert!(!looks_given(&workspace('a', "/work/orbit", "")));
        // One that shares a folder has none of its own to tell by.
        assert!(!looks_given(&beside('b', "/work/orbit", "Release notes for March")));
        assert!(looks_given(&beside('b', "/work/orbit", "Release notes for March. All of them, also the late ones")));
    }

    #[test]
    fn what_a_person_named_is_kept_with_the_names_and_read_from_a_file_of_before() {
        let mut data = Data { workspaces: vec![workspace('a', "/work/orbit", ""), workspace('b', "/work/trees/orbit/sign-in", "Sign in"), beside('c', "/work/orbit", "Release notes")], ..Default::default() };
        data.give(&"b".repeat(32));
        let read = |bytes: &[u8]| {
            let mut read = Data { workspaces: data.workspaces.iter().filter(|w| !w.additional).cloned().collect(), ..Default::default() };
            assert_eq!(read.decode_names(bytes), Some(Told::default()));
            read
        };
        let bytes = data.encode_names();
        assert!(read(&bytes) == data);
        // The same file without its end, as the version before writes it:
        // the folder has the very name, so that nothing says a person gave it.
        let mut before = bytes[4..bytes.len() - 4 - 4 - 32].to_vec();
        before.splice(0..0, u32::to_le_bytes(before.len() as u32));
        let earlier = read(&before);
        assert!(earlier.workspaces == data.workspaces && earlier.given.is_empty());
        // One that leaves takes that along, and so does an emptied name.
        let mut fewer = data.clone();
        fewer.workspaces.retain(|w| w.folder != "/work/trees/orbit/sign-in");
        fewer.keep_given();
        assert!(fewer.given.is_empty());
    }
}

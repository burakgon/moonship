//! The way out of a list of projects that does not read, as one of a later
//! version or one that the disk does not hand out. Nothing is written over it,
//! and it is asked for again by itself ([`Catalog::look_again`]). Where that
//! does not help a person would stand before a sentence for good. So they are
//! told why it does not read, and can go on without it: with the last copy that
//! reads, or with a new one. Moonship does neither by itself, and the file is
//! kept beside the new one, under a name that is told.
use super::super::tools::tilde;
use super::*;
use crate::notifications::{Kind, New};
use crate::store::Why as Trouble;

/// The file that does not read, the list's own or that of the names, and why.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Unread {
    pub file: PathBuf,
    why: Why,
}

#[derive(Clone, Debug, PartialEq)]
enum Why {
    /// Another version wrote it, which is a later one: each reads those before.
    Later,
    /// It leads to what is not there now, as on a disk that is away.
    Away,
    /// Larger than any that Moonship writes.
    Large,
    /// Somebody else's, or no file at all.
    Foreign,
    /// The system does not hand it out, in its own words.
    Refused(String),
}

impl Unread {
    /// Why `file` was not read a moment ago.
    pub fn of(file: PathBuf) -> Self {
        let why = match crate::store::Store::new(&file).at_most(MAX_BYTES as u64).read() {
            Err(trouble) => match trouble.why {
                Trouble::Unread(why) => Why::Refused(why),
                Trouble::Large => Why::Large,
                _ => Why::Away,
            },
            Ok(Some(bytes)) if bytes.get(4).is_some_and(|version| *version > VERSION) => Why::Later,
            Ok(_) => Why::Foreign,
        };
        Self { file, why }
    }

    pub fn says(&self) -> String {
        let file = tilde(&self.file);
        match &self.why {
            Why::Later => format!("Cannot read Projects: {file} was written by a later version of Moonship. Update Moonship on this computer."),
            Why::Away => format!("Cannot read Projects: {file} leads to a file that is not there now."),
            Why::Large => format!("Cannot read Projects: {file} is larger than any list of projects."),
            Why::Foreign => format!("Cannot read Projects: {file} is not a file of your own."),
            Why::Refused(why) => format!("Cannot read Projects: {file} cannot be read ({why})."),
        }
    }

    /// The same for a person who asked nothing.
    pub fn tells(&self) -> New {
        let way = if self.why == Why::Away { "Moonship goes on with them once it is there again." } else { "In Moonship’s window, New Work offers to go on without that file." };
        New::new(Kind::Failed, "Moonship cannot read your projects").body(format!("{} {way}", self.says())).key(DAMAGED)
    }
}

/// Where the list at `list` leads nowhere now, as its folder is on a disk that
/// is away: that is not the same as none.
pub(super) fn away(list: &Path) -> Option<Unread> {
    let leads = crate::store::Store::new(list).itself();
    leads.is_err_and(|trouble| trouble.why == Trouble::Away).then(|| Unread { file: list.to_owned(), why: Why::Away })
}

/// Said where there is nothing to do.
const READS: &str = "Moonship can read your projects. There is nothing to recover.";

impl Catalog {
    /// What a person can do about a list that does not read, as JSON: why it
    /// does not, and which of the two ways there are. Nothing is changed.
    pub fn recovers(&mut self) -> Result<String, String> {
        self.looks();
        let unread = self.unread.as_ref().ok_or(READS)?;
        let there = unread.file.symlink_metadata().is_ok();
        let copy = there && mend::copy_of(&unread.file, self.list.as_deref()).is_some();
        Ok(format!(r#"{{"version":1,"why":{},"file":{},"copy":{copy},"new":{there}}}"#, crate::json::quoted(&unread.says()), crate::json::quoted(&tilde(&unread.file))))
    }

    /// Goes on without the file that does not read, as a person chose: with the
    /// last copy of it that reads, or `new`. What it is called from then on is
    /// told. One that reads by now is none of these, and goes on as it is.
    pub fn recover(&mut self, new: bool) -> Result<String, String> {
        self.asked = None;
        self.looks();
        let (Some(unread), Some(list)) = (self.unread.clone(), self.list.clone()) else { return Ok(r#"{"version":1}"#.into()) };
        let copy = mend::copy_of(&unread.file, Some(&list)).filter(|_| !new);
        if copy.is_none() && !new {
            return Err("There is no copy of your projects that Moonship can read.".into());
        }
        let refused = |e: io::Error| format!("Cannot put {} aside: {}. Nothing was changed.", tilde(&unread.file), crate::store::words(&e));
        let aside = tilde(&mend::begin_without(&list, &unread.file, copy.as_deref()).map_err(refused)?);
        let (title, goes_on) = match (new, unread.file == list) {
            (false, _) => ("Your projects are as they were last read", "Moonship goes on with the last copy that it can read: what changed after it may be missing."),
            (true, true) => ("The list of projects begins anew", "Add your projects again: their folders are as they were."),
            (true, false) => ("The names of your work begin anew", "Moonship goes on with your projects, and without the names that work in them had."),
        };
        self.asked = None;
        self.looks();
        self.mended = Some(New::new(Kind::Failed, title).body(format!("{goes_on} The file that it could not read is kept as {aside}.")).key(DAMAGED));
        Ok(format!(r#"{{"version":1,"kept":{}}}"#, crate::json::quoted(&aside)))
    }
}

#[cfg(test)]
mod tests {
    use super::super::temps::tests::{lab, opened};
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn folders(catalog: &Catalog) -> Vec<&str> {
        catalog.data.workspaces.iter().map(|w| w.folder.as_str()).collect()
    }

    /// The list of a person in `lab`, and then another in its place.
    fn with(lab: &Path, file: &str, bytes: &[u8]) -> Catalog {
        let mut catalog = opened(lab);
        for folder in ["/work/orbit", "/work/atlas"] {
            catalog.add(folder, "", false, Some(folder.into())).unwrap();
        }
        catalog.add("/work/orbit", "Review", true, Some("/work/orbit".into())).unwrap();
        // A name of its own, as what a rename puts there has: the copy stays.
        restore::write(&beside(&lab.join("restore.projects"), file), bytes).unwrap();
        opened(lab)
    }

    fn later() -> Vec<u8> {
        [&5u32.to_le_bytes()[..], &[VERSION + 1], &[0; 4]].concat()
    }

    #[test]
    fn a_list_of_a_later_version_is_put_aside_only_as_the_person_says_and_goes_on_with_its_copy_or_anew() {
        for new in [false, true] {
            let lab = lab(&format!("recover-{new}"));
            let mut catalog = with(&lab, "", &later());
            let list = lab.join("restore.projects");
            let told = catalog.recovers().unwrap();
            assert!(told.contains("was written by a later version of Moonship") && told.contains(r#""copy":true,"new":true"#), "{told}");
            assert_eq!(std::fs::read(&list).unwrap(), later(), "nothing by itself");
            let kept = catalog.recover(new).unwrap();
            let aside = lab.join("restore.projects.aside-1");
            assert!(kept.contains("restore.projects.aside-1") && std::fs::read(&aside).unwrap() == later(), "{kept}");
            let said = catalog.take_mended().unwrap();
            assert!(said.body.ends_with("restore.projects.aside-1."), "{said:?}");
            let of: &[&str] = if new { &[] } else { &["/work/orbit", "/work/atlas", "/work/orbit"] };
            assert_eq!(folders(&catalog), of);
            assert!(catalog.look_again() && catalog.take_changed() && catalog.recovers() == Err(READS.into()));
            // From here on it is a list as any other, and the next start has it
            // without a word.
            catalog.add("/work/notes", "", false, None).unwrap();
            let next = opened(&lab);
            assert!(next.mended.is_none() && next.data == catalog.data && folders(&next).len() == of.len() + 1);
            std::fs::remove_dir_all(lab).unwrap();
        }
    }

    #[test]
    fn names_that_do_not_read_cost_no_project() {
        let lab = lab("recover-names");
        let mut catalog = with(&lab, ".names", &later());
        let _ = std::fs::remove_file(lab.join("restore.projects.names.flushed"));
        let told = catalog.recovers().unwrap();
        assert!(told.contains("restore.projects.names") && told.contains(r#""copy":false,"new":true"#), "{told}");
        assert_eq!(catalog.recover(false), Err("There is no copy of your projects that Moonship can read.".into()));
        assert!(catalog.is_unread());
        catalog.recover(true).unwrap();
        // What shares the folder of a project is known by that file alone.
        assert_eq!(folders(&catalog), ["/work/orbit", "/work/atlas"]);
        assert!(opened(&lab).data == catalog.data && lab.join("restore.projects.names.aside-1").exists());
        std::fs::remove_dir_all(lab).unwrap();
    }

    #[test]
    fn what_keeps_a_list_from_being_read_is_said() {
        let lab = lab("recover-why");
        let list = lab.join("restore.projects");
        let says = |catalog: &Catalog| catalog.unreadable();
        // Nobody reads it, and it goes aside all the same.
        drop(with(&lab, "", &later()));
        std::fs::set_permissions(&list, std::fs::Permissions::from_mode(0o000)).unwrap();
        let mut catalog = opened(&lab);
        assert!(says(&catalog).contains("cannot be read ("), "{}", says(&catalog));
        catalog.recover(true).unwrap();
        assert!(folders(&catalog).is_empty() && !catalog.is_unread());
        std::fs::remove_file(&list).unwrap();
        std::fs::create_dir(&list).unwrap();
        assert!(says(&opened(&lab)).contains("cannot be read (") || says(&opened(&lab)).contains("is not a file of your own"), "{}", says(&opened(&lab)));
        std::fs::remove_dir(&list).unwrap();
        // Whole all the same: a version that has room for more wrote it.
        restore::write(&list, &[&(MAX_BYTES as u32).to_le_bytes()[..], &vec![VERSION; MAX_BYTES][..]].concat()).unwrap();
        assert!(says(&opened(&lab)).contains("is larger than any list of projects"), "{}", says(&opened(&lab)));
        // Its folder is on a disk that is away: none of the two ways is there,
        // and nothing is taken for none.
        let away = lab.join("away");
        std::os::unix::fs::symlink(lab.join("disk"), &away).unwrap();
        let mut catalog = opened(&away);
        assert!(catalog.is_unread() && says(&catalog).contains("leads to a file that is not there now"), "{}", says(&catalog));
        assert!(catalog.recovers().unwrap().contains(r#""copy":false,"new":false"#));
        std::fs::create_dir(lab.join("disk")).unwrap();
        catalog.asked = None;
        assert!(catalog.look_again() && catalog.add("/work/orbit", "", false, None).is_ok());
        std::fs::remove_dir_all(lab).unwrap();
    }
}

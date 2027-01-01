//! A plan the agent wrote as a file of the project (0.53): in the folder the
//! chat works in, called as its heading. A file that is there is never written
//! over unasked: its name goes back, and the person says it.

use super::{J, Talk};
use std::io::{ErrorKind, Write};
use std::path::Path;

/// What clients ask for it by.
pub(super) const SAVE: &str = "save-plan";
/// The longest name of one, without its ending.
const NAMED: usize = 80;

/// The name of the file of the plan `text`: its first heading, else its first
/// words, small and joined by dashes.
fn name(text: &str) -> String {
    let lines = || text.lines().map(str::trim).filter(|line| !line.is_empty());
    let heading = lines().find_map(|line| line.strip_prefix('#')).or_else(|| lines().next()).unwrap_or_default();
    let mut out = String::new();
    for sign in heading.trim_start_matches('#').chars().flat_map(char::to_lowercase) {
        let sign = match sign {
            // What a capital İ leaves behind.
            '\u{307}' => continue,
            'ı' => 'i',
            'ş' => 's',
            'ğ' => 'g',
            'ç' => 'c',
            'ö' => 'o',
            'ü' => 'u',
            sign if sign.is_alphanumeric() => sign,
            _ if out.is_empty() || out.ends_with('-') => continue,
            _ => '-',
        };
        if out.len() + sign.len_utf8() > NAMED {
            break;
        }
        out.push(sign);
    }
    let out = out.trim_end_matches('-');
    format!("{}.md", if out.is_empty() { "plan" } else { out })
}

/// Writes it into `folder`: its name, and whether it was written. It was not
/// where a file of that name is there and nobody said `over`.
fn save(folder: &Path, text: &str, over: bool) -> std::io::Result<(String, bool)> {
    let (name, body) = (name(text), format!("{}\n", text.trim_end()));
    let path = folder.join(&name);
    if over {
        let beside = folder.join(format!(".{name}.{}", std::process::id()));
        let written = std::fs::write(&beside, body).and_then(|()| crate::restore::place(&beside, &path));
        if written.is_err() {
            let _ = std::fs::remove_file(&beside);
        }
        return written.map(|()| (name, true));
    }
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
        // A part of it would be taken for a plan of theirs the next time.
        Ok(mut file) => file.write_all(body.as_bytes()).and_then(|()| crate::restore::flushed(file.sync_all())).inspect_err(|_| drop(std::fs::remove_file(&path))).map(|()| (name, true)),
        // The same plan saved twice is there.
        Err(why) if why.kind() == ErrorKind::AlreadyExists => {
            let same = std::fs::read(&path).is_ok_and(|there| there == body.as_bytes());
            Ok((name, same))
        }
        Err(why) => Err(why),
    }
}

/// What the folder is called.
fn called(folder: &Path) -> String {
    folder.file_name().unwrap_or(folder.as_os_str()).to_string_lossy().into_owned()
}

impl Talk {
    /// The plan of the item asked for, into the folder of the chat.
    pub(super) fn save_plan(&mut self, request: &J) -> Result<J, String> {
        let item = request.str("id").and_then(|id| self.item_or_within(id)).ok_or("There is no such item.")?;
        let text = item.str("text").filter(|text| item.flag("plan") && !text.trim().is_empty()).ok_or("There is no plan in that message.")?;
        let folder = Path::new(self.head.str("folder").unwrap_or_default());
        if !folder.is_absolute() {
            return Err("This chat has no folder to save it in.".into());
        }
        let (name, written) = save(folder, text, request.flag("over")).map_err(|why| format!("The plan was not saved in {} ({why}).", called(folder)))?;
        let told = J::obj().with("name", name.as_str()).with("in", called(folder));
        Ok(if written { told } else { told.with("there", true) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plan_is_called_as_its_heading_and_writes_over_nothing_unasked() {
        assert_eq!(name("Some words\n\n## Add a Login: step 1!\n\nMore"), "add-a-login-step-1.md");
        assert_eq!(name("# İşi böl, ağı ölç"), "isi-bol-agi-olc.md");
        assert_eq!((name("# ../.."), name("Only words here")), ("plan.md".into(), "only-words-here.md".into()));
        assert!(name(&"é".repeat(300)).len() <= NAMED + 3);

        let folder = std::env::temp_dir().join(format!("moonship-plan-file-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let there = folder.join("one.md");
        assert_eq!(save(&folder, "# One\n\nFirst\n\n", false).unwrap(), ("one.md".into(), true));
        assert_eq!(std::fs::read_to_string(&there).unwrap(), "# One\n\nFirst\n");
        // The same once more is there; another is asked about.
        assert_eq!(save(&folder, "# One\n\nFirst", false).unwrap(), ("one.md".into(), true));
        assert_eq!(save(&folder, "# One\n\nSecond", false).unwrap(), ("one.md".into(), false));
        assert_eq!(std::fs::read_to_string(&there).unwrap(), "# One\n\nFirst\n");
        assert_eq!(save(&folder, "# One\n\nSecond", true).unwrap(), ("one.md".into(), true));
        assert_eq!(std::fs::read_to_string(&there).unwrap(), "# One\n\nSecond\n");
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// As a share of another computer is for a Mac: it takes the file, and knows
    /// no word to flush it by.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_plan_and_a_conversation_are_written_on_a_drive_that_flushes_nothing_at_a_word() {
        let folder = std::env::temp_dir().join(format!("moonship-plan-no-flush-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let there = folder.clone();
        let written = std::thread::spawn(move || {
            crate::sys::flushes_nothing();
            (save(&there, "# One\n\nFirst", false).map_err(|why| why.to_string()), crate::chat::export::place(&there, "Two.md", b"Second"))
        });
        assert_eq!(written.join().unwrap(), (Ok(("one.md".into(), true)), Ok(folder.join("Two.md"))));
        let read = |name: &str| std::fs::read_to_string(folder.join(name)).unwrap();
        assert_eq!([read("one.md"), read("Two.md")], ["# One\n\nFirst\n", "Second"]);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}

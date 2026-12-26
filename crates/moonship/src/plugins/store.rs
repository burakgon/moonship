//! Where Plugins are kept, and what a person allowed of each: its source,
//! its commit, and the sum of its files (ADR-0080).

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// What a person allowed of a Plugin, and what is kept of its use.
#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    /// The Git address or the folder it came from.
    pub source: String,
    /// Where it came by Git; empty for a folder, whose sum is its pin.
    pub commit: String,
    pub sum: String,
    pub on: bool,
    /// The agent last chosen for each command, by the command's id.
    pub last: Vec<(String, String)>,
}

impl Kept {
    pub fn parse(text: &str) -> Option<Kept> {
        let mut kept = Kept { source: String::new(), commit: String::new(), sum: String::new(), on: true, last: Vec::new() };
        for line in text.lines() {
            let Some((name, value)) = line.split_once(" = ") else { continue };
            match name {
                "source" => kept.source = value.to_owned(),
                "commit" => kept.commit = value.to_owned(),
                "sum" => kept.sum = value.to_owned(),
                "on" => kept.on = value == "yes",
                _ => {
                    if let Some(command) = name.strip_prefix("last.") {
                        kept.last.push((command.to_owned(), value.to_owned()));
                    }
                }
            }
        }
        (!kept.source.is_empty() && kept.sum.len() == 64).then_some(kept)
    }

    pub fn text(&self) -> String {
        let mut text = format!("source = {}\ncommit = {}\nsum = {}\non = {}\n", self.source, self.commit, self.sum, if self.on { "yes" } else { "no" });
        for (command, agent) in &self.last {
            text.push_str(&format!("last.{command} = {agent}\n"));
        }
        text
    }

    pub fn last(&self, command: &str) -> Option<&str> {
        self.last.iter().find(|(of, _)| of == command).map(|(_, agent)| agent.as_str())
    }

    pub fn chose(&mut self, command: &str, agent: &str) {
        self.last.retain(|(of, _)| of != command);
        self.last.push((command.to_owned(), agent.to_owned()));
    }
}

/// The SHA-256 of every file under `root` but Git's own: of each its path,
/// whether it runs, and its bytes, in the order of their paths. A link is
/// summed by where it leads, which must be inside `root`.
pub fn sum(root: &Path) -> Result<String, String> {
    Ok(sum_of(&files(root)?))
}

/// Every file under `root` but Git's own, by its path, with what is summed
/// of it, in the order of their paths.
pub fn files(root: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut files = Vec::new();
    walk(root, root, &mut files)?;
    files.sort();
    Ok(files)
}

pub fn sum_of(files: &[(String, Vec<u8>)]) -> String {
    let mut all = Vec::new();
    for (path, entry) in files {
        all.extend_from_slice(path.as_bytes());
        all.push(0);
        all.extend_from_slice(entry);
        all.push(0);
    }
    hex(&crate::sys::sha256(&all))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Every file under `folder`, by its path from `root`, with what is summed
/// of it.
fn walk(root: &Path, folder: &Path, files: &mut Vec<(String, Vec<u8>)>) -> Result<(), String> {
    let entries = std::fs::read_dir(folder).map_err(|e| format!("{} cannot be read: {e}", folder.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let named = path.strip_prefix(root).map_err(|e| e.to_string())?.to_string_lossy().into_owned();
        if named == ".git" {
            continue;
        }
        let meta = std::fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
        if meta.file_type().is_symlink() {
            let target = std::fs::read_link(&path).map_err(|e| e.to_string())?;
            if !path.canonicalize().is_ok_and(|real| real.starts_with(root)) {
                return Err(format!("{named} leads out of the plugin."));
            }
            files.push((named, [b"link:".as_slice(), target.to_string_lossy().as_bytes()].concat()));
        } else if meta.is_dir() {
            walk(root, &path, files)?;
        } else if meta.is_file() {
            let bytes = std::fs::read(&path).map_err(|e| format!("{named} cannot be read: {e}"))?;
            let runs = if meta.permissions().mode() & 0o111 != 0 { "x" } else { "-" };
            files.push((named, [runs.as_bytes(), b":", &crate::sys::sha256(&bytes)].concat()));
        } else {
            return Err(format!("{named} is not a file."));
        }
    }
    Ok(())
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A folder of the tests' own, empty.
    pub struct Lab(pub PathBuf);

    impl Lab {
        pub fn new(name: &str) -> Lab {
            let folder = std::env::temp_dir().join(format!("ms-plugins-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            Lab(folder.canonicalize().unwrap())
        }

        pub fn at(&self, path: &str) -> PathBuf {
            self.0.join(path)
        }

        pub fn write(&self, path: &str, text: &str) {
            std::fs::create_dir_all(self.at(path).parent().unwrap()).unwrap();
            std::fs::write(self.at(path), text).unwrap();
        }
    }

    impl Drop for Lab {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_sum_is_of_the_files_whatever_order_they_were_written_in() {
        let lab = Lab::new("order");
        lab.write("a/SKILL.md", "one");
        lab.write("a/b.sh", "two");
        lab.write("z.txt", "three");
        lab.write("b/SKILL.md", "three");
        lab.write("b/z.txt", "two");
        lab.write("b/b.sh", "one");
        let other = Lab::new("order-other");
        other.write("z.txt", "three");
        other.write("a/b.sh", "two");
        other.write("a/SKILL.md", "one");
        other.write("b/b.sh", "one");
        other.write("b/z.txt", "two");
        other.write("b/SKILL.md", "three");
        assert_eq!(sum(&lab.0).unwrap(), sum(&other.0).unwrap());
        assert_eq!(sum(&lab.0).unwrap().len(), 64);
    }

    #[test]
    fn a_changed_file_name_or_mode_changes_the_sum() {
        let lab = Lab::new("changed");
        lab.write("run.sh", "echo one");
        let first = sum(&lab.0).unwrap();
        lab.write("run.sh", "echo two");
        let second = sum(&lab.0).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(lab.at("run.sh"), std::fs::Permissions::from_mode(0o755)).unwrap();
        let third = sum(&lab.0).unwrap();
        std::fs::rename(lab.at("run.sh"), lab.at("go.sh")).unwrap();
        let fourth = sum(&lab.0).unwrap();
        assert!(first != second && second != third && third != fourth);
    }

    #[test]
    fn what_git_keeps_is_no_part_of_the_sum() {
        let lab = Lab::new("git-kept");
        lab.write("SKILL.md", "one");
        let without = sum(&lab.0).unwrap();
        lab.write(".git/HEAD", "ref: refs/heads/main");
        assert_eq!(sum(&lab.0).unwrap(), without);
    }

    #[test]
    fn a_link_out_of_the_plugin_is_refused_and_one_inside_is_summed() {
        let lab = Lab::new("links");
        lab.write("skill/SKILL.md", "one");
        std::os::unix::fs::symlink("skill/SKILL.md", lab.at("README.md")).unwrap();
        assert!(sum(&lab.0).is_ok());
        std::os::unix::fs::symlink("/etc/hosts", lab.at("hosts")).unwrap();
        assert_eq!(sum(&lab.0).unwrap_err(), "hosts leads out of the plugin.");
    }

    #[test]
    fn what_was_allowed_reads_back_as_it_was_written() {
        let kept = Kept { source: "https://github.com/someone/post-quantum-migrate".into(), commit: "0123abcd".into(), sum: "ff".repeat(32), on: false, last: vec![("sweep".into(), "codex".into())] };
        assert_eq!(Kept::parse(&kept.text()), Some(kept));
        assert_eq!(Kept::parse("source = x\n"), None);
    }
}

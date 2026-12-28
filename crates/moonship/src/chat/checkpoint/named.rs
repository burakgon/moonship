//! What changed between two trees, by its files' names: how many, how many
//! lines came and went, and of the files those that changed most.

use crate::chat::js::J;

/// The most files that are told by name.
pub const MOST: usize = 12;
/// Among so many made and so many gone at once it is looked which of them was
/// moved with a change; more of them are moved only where they are the same.
pub const MOVED_AMONG: &str = "-l200";

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Counts {
    pub files: u64,
    pub add: u64,
    pub del: u64,
    /// Those with the most lines first, at most [`MOST`].
    pub named: Vec<Named>,
}

/// A file that changed, by its way in the folder whose files are kept.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Named {
    pub path: String,
    /// The lines that came and went; none of what is no text.
    pub lines: Option<(u64, u64)>,
    /// "new", "gone" or "moved", then from where; else it was changed.
    pub how: Option<&'static str>,
    pub was: Option<String>,
}

impl Named {
    fn json(&self) -> J {
        let mut told = J::obj().with("path", self.path.as_str());
        if let Some((add, del)) = self.lines {
            told.set("add", add);
            told.set("del", del);
        }
        if let Some(how) = self.how {
            told.set("how", how);
        }
        if let Some(was) = &self.was {
            told.set("was", was.as_str());
        }
        told
    }

    fn of(told: &J) -> Option<Named> {
        let lines = told.num("add").zip(told.num("del")).map(|(add, del)| (add as u64, del as u64));
        let how = ["new", "gone", "moved"].into_iter().find(|how| told.str("how") == Some(how));
        Some(Named { path: told.str("path")?.to_owned(), lines, how, was: told.str("was").map(str::to_owned) })
    }
}

impl Counts {
    /// As an item tells them.
    pub fn tell(&self, item: &mut J) {
        item.set("files", self.files);
        item.set("add", self.add);
        item.set("del", self.del);
        // Of those kept by a program from before 0.51 the names are not known.
        item.remove("named");
        if !self.named.is_empty() {
            item.set("named", J::Arr(self.named.iter().map(Named::json).collect()));
        }
    }

    pub fn of(told: &J) -> Option<Counts> {
        let count = |key: &str| told.num(key).map(|n| n as u64);
        Some(Counts { files: count("files")?, add: count("add")?, del: count("del")?, named: told.arr("named").iter().filter_map(Named::of).collect() })
    }
}

#[cfg(test)]
impl From<(u64, u64, u64)> for Counts {
    fn from((files, add, del): (u64, u64, u64)) -> Counts {
        Counts { files, add, del, named: Vec::new() }
    }
}

/// What tests compare: how many, without the names.
#[cfg(test)]
pub trait Sums {
    fn sums(&self) -> Option<(u64, u64, u64)>;
}

#[cfg(test)]
impl Sums for Option<Counts> {
    fn sums(&self) -> Option<(u64, u64, u64)> {
        self.as_ref().map(|counts| (counts.files, counts.add, counts.del))
    }
}

/// What Git tells of a difference with `--raw --numstat -z -M`, and the one
/// file it is of, by its way in the repository, where it is of one. `scope` is
/// the folder in that whose files are kept.
pub fn counts(told: &[u8], scope: &str) -> (Counts, Option<String>) {
    let mut words = told.split(|&byte| byte == 0).map(|word| String::from_utf8_lossy(word).into_owned());
    let mut how: std::collections::HashMap<String, &'static str> = std::collections::HashMap::new();
    let (mut counts, mut all, mut one) = (Counts::default(), Vec::new(), None);
    let short = |path: &str| path.strip_prefix(scope).unwrap_or(path).to_owned();
    while let Some(word) = words.next() {
        // ":100644 100644 OLD NEW M", then its name; of one moved both.
        if let Some(raw) = word.strip_prefix(':') {
            let state = raw.rsplit(' ').next().and_then(|state| state.chars().next()).unwrap_or('M');
            let Some(path) = words.next() else { break };
            let path = if matches!(state, 'R' | 'C') { words.next().unwrap_or(path) } else { path };
            match state {
                'A' | 'C' => drop(how.insert(path, "new")),
                'D' => drop(how.insert(path, "gone")),
                'R' => drop(how.insert(path, "moved")),
                _ => {}
            }
            continue;
        }
        // "ADD\tDEL\tNAME"; of one moved the two names after it. What is no
        // text counts "-".
        let mut parts = word.splitn(3, '\t');
        let (Some(add), Some(del), Some(path)) = (parts.next(), parts.next(), parts.next()) else { continue };
        let (was, path) = if path.is_empty() {
            let (Some(was), Some(path)) = (words.next(), words.next()) else { break };
            (Some(was), path)
        } else {
            (None, path.to_owned())
        };
        let lines = add.parse::<u64>().ok().zip(del.parse::<u64>().ok());
        counts.files += 1;
        counts.add += lines.map_or(0, |(add, _)| add);
        counts.del += lines.map_or(0, |(_, del)| del);
        one = (counts.files == 1).then(|| path.clone());
        let how = how.get(&path).copied();
        all.push(Named { path: short(&path), lines, how, was: was.filter(|_| how == Some("moved")).map(|was| short(&was)) });
    }
    all.sort_by(|a, b| {
        let lines = |one: &Named| one.lines.map_or(0, |(add, del)| add + del);
        lines(b).cmp(&lines(a)).then_with(|| a.path.cmp(&b.path))
    });
    all.truncate(MOST);
    counts.named = all;
    (counts, one)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_git_tells_of_a_difference_names_the_files_with_the_most_lines_first() {
        let raw = [":100644 100644 a1 b1 M", "web/src/a.rs", ":000000 100644 00 b2 A", "web/yeni dosya.md", ":100644 000000 a3 00 D", "web/old.rs", ":100644 100644 a4 b4 R086", "web/src/one.rs", "web/src/two.rs", ":000000 100644 00 b5 A", "web/logo.png"];
        let lines = ["2\t1\tweb/src/a.rs", "40\t0\tweb/yeni dosya.md", "0\t9\tweb/old.rs", "3\t3\t", "web/src/one.rs", "web/src/two.rs", "-\t-\tweb/logo.png"];
        let told = raw.iter().chain(&lines).map(|word| format!("{word}\0")).collect::<String>();
        let (counts, one) = counts(told.as_bytes(), "web/");
        assert_eq!((counts.files, counts.add, counts.del, one), (5, 45, 13, None));
        let mut item = J::obj();
        counts.tell(&mut item);
        assert_eq!(item.get("named").unwrap().text(), r#"[{"path":"yeni dosya.md","add":40,"del":0,"how":"new"},{"path":"old.rs","add":0,"del":9,"how":"gone"},{"path":"src/two.rs","add":3,"del":3,"how":"moved","was":"src/one.rs"},{"path":"src/a.rs","add":2,"del":1},{"path":"logo.png","how":"new"}]"#);
        assert_eq!(Counts::of(&item), Some(counts));
        // One alone is named by its way in the repository too; of many the
        // first twelve are.
        assert_eq!(super::counts(b":100644 100644 a b M\0web/a.rs\x001\t1\tweb/a.rs\0", "web/").1.as_deref(), Some("web/a.rs"));
        let many: String = (0..20).map(|n| format!("{n}\t0\tf{n:02}\0")).collect();
        let (counts, _) = super::counts(many.as_bytes(), "");
        assert_eq!((counts.files, counts.named.len(), counts.named[0].path.as_str()), (20, MOST, "f19"));
        assert_eq!(super::counts(b"", ""), (Counts::default(), None));
    }
}

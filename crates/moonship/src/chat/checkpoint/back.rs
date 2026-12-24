//! The files of the turns that go from a conversation in a Terminal, taken
//! back: a file goes back only where one of those turns changed it and
//! nobody did since. What the person changed after a turn, or between two
//! of them, stays as it is, and is named where a turn had changed it too.

use super::{Going, Record, Repo, Restored, Taken};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::os::unix::fs::MetadataExt;

/// What is known of the files of a turn that goes, or of several that ran
/// as one: the checkpoints of just before it began and just after it ended.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Work {
    /// In milliseconds since 1970.
    pub began: f64,
    pub before: Option<String>,
    /// `before` with what commits brought in meanwhile laid over it (a pull,
    /// a checkout), where any did: that is not the turn's change.
    pub base: Option<String>,
    pub after: Option<String>,
    /// Files that changed as it had begun and before they were kept, or as
    /// it had ended: its change and somebody else's cannot be told apart.
    pub unsure: Vec<String>,
    /// Somebody else changed files at the same time, or may have: none of
    /// its changes can be told apart from theirs.
    pub mixed: bool,
}

/// The files that changed since before the first turn that goes, as told by
/// one tree after another.
#[derive(Default)]
struct Changes<'a> {
    /// The tree that holds each as it was before the first of the turns that
    /// changed it.
    was: HashMap<String, &'a str>,
    /// Those that somebody else changed after that, or may have.
    stay: HashSet<String>,
}

impl<'a> Changes<'a> {
    /// `paths` changed since tree `from`, in one of the turns.
    fn by_a_turn(&mut self, paths: HashSet<String>, from: &'a str) {
        for path in paths {
            self.was.entry(path).or_insert(from);
        }
    }

    /// `paths` changed between two turns, or after the last: a change of the
    /// person's, or of another program of theirs.
    fn by_others(&mut self, paths: HashSet<String>) {
        self.stay.extend(paths.into_iter().filter(|path| self.was.contains_key(path)));
    }

    /// `paths` changed since tree `from`, and nobody knows whether a turn
    /// did it.
    fn by_anyone(&mut self, paths: HashSet<String>, from: &'a str) {
        self.stay.extend(paths.iter().cloned());
        self.by_a_turn(paths, from);
    }
}

/// What turns changed, about to go back ([`Repo::take_back`]): nothing did yet.
#[derive(Debug)]
pub struct TakingBack {
    /// The files as they are now, and as they will be, two checkpoints.
    pub before: String,
    pub to: String,
    going: Going,
    /// When the first of the turns began, and what was left out of its files.
    began: f64,
    then: HashSet<String>,
    /// Those that stay as the person has them.
    stayed: BTreeSet<String>,
}

impl Repo {
    /// Finds what `works` changed, the turns that go in the order they ran,
    /// for [`Repo::take_back`]. Each file goes to what it was before the
    /// first of them that changed it, and only where nobody else changed it
    /// after that: one changed since, between two of them, or in a turn whose
    /// files are not known, stays as the person has it and is named
    /// (`kept_as_they_are`). The files as they are now are kept first, and
    /// nothing is taken back if they cannot be. What the going back leaves
    /// is kept too (`to`): with both an undo brings back what went, also
    /// where this is cut short once a file is written.
    pub fn taking_back(&self, conversation: &str, works: &[Work], what: &str) -> Result<TakingBack, String> {
        let trees: HashSet<&str> = works.iter().flat_map(|work| [&work.before, &work.base, &work.after]).flatten().map(String::as_str).collect();
        let records = self.records(conversation, &trees)?;
        let known = |tree: &'_ Option<String>| tree.as_deref().and_then(|tree| records.get_key_value(tree)).map(|(tree, _)| tree.as_str());
        let mut at = works.first().and_then(|work| known(&work.before)).ok_or(super::LOST)?;
        let now = self.take(conversation, what).map_err(|why| format!("The files as they are could not be kept, so nothing was taken back ({why})."))?;
        let mut changes = Changes::default();
        // Whether what changed since `at` may be a turn's, not known which.
        let mut unsure = false;
        for work in works {
            if let Some(before) = known(&work.before) {
                let between = self.names(at, before)?;
                if unsure { changes.by_anyone(between, at) } else { changes.by_others(between) }
                (at, unsure) = (before, false);
            } else {
                unsure = true;
            }
            let began = at;
            if let Some(after) = known(&work.after) {
                let base = known(&work.base).filter(|_| !unsure).unwrap_or(at);
                if base != at {
                    changes.by_others(self.names(at, base)?);
                }
                let inside = self.names(base, after)?;
                if unsure || work.mixed { changes.by_anyone(inside, at) } else { changes.by_a_turn(inside, at) }
                (at, unsure) = (after, false);
            } else {
                unsure = true;
            }
            changes.by_anyone(work.unsure.iter().cloned().collect(), began);
        }
        let since = self.names(at, &now.tree)?;
        if unsure { changes.by_anyone(since, at) } else { changes.by_others(since) }
        // What is as it was then already needs nothing, and no word.
        let mut goes: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for (path, tree) in changes.was {
            goes.entry(tree).or_default().push(path);
        }
        let (mut to, mut only, mut stayed) = (now.tree.clone(), HashSet::new(), BTreeSet::new());
        let there = |path: &str| std::fs::symlink_metadata(self.top.join(path)).is_ok_and(|meta| !meta.is_dir());
        for (tree, paths) in goes {
            let differs = self.names(tree, &now.tree)?;
            let (paths, same): (Vec<String>, Vec<String>) = paths.into_iter().partition(|path| differs.contains(path));
            // There all the same, though neither holds it: Git ignores by now
            // what a turn made, and it is let be. Or as it was kept, and
            // changed by then already.
            stayed.extend(same.into_iter().filter(|path| there(path) && (!self.was_there(path) || works.iter().any(|work| work.unsure.contains(path)))));
            let (stay, back): (Vec<String>, Vec<String>) = paths.into_iter().partition(|path| changes.stay.contains(path));
            stayed.extend(stay);
            if !back.is_empty() {
                to = self.laid_over(&to, tree, &back)?;
                only.extend(back);
            }
        }
        if to != now.tree {
            self.keep(conversation, &Taken { tree: to.clone(), head: now.head.clone(), ..Taken::default() }, "files as they were taken back")?;
        }
        let (began, then): (f64, HashSet<String>) = works.first().map_or_else(Default::default, |work| (work.began, known(&work.before).map(|tree| records[tree].left.iter().cloned().collect()).unwrap_or_default()));
        // What any of them left out stays, whichever a file goes back to.
        let mut record = Record::default();
        for (_, one) in records {
            record.left.extend(one.left);
            record.unsure |= one.unsure;
            record.unnamed |= one.unnamed;
        }
        let before = now.tree.clone();
        Ok(TakingBack { going: self.ready(&to, &record, now, Some(&only), true)?, before, to, began, then, stayed })
    }

    /// Changes the files, each on its own. Nothing fails as a whole any more.
    pub fn take_back(&self, taking: TakingBack) -> Restored {
        let TakingBack { to, going, began, then, mut stayed, .. } = taking;
        let mut restored = self.go(going);
        restored.to = Some(to);
        // No checkpoint holds these. One that changed since the first of the
        // turns began, or went, is named; and so is a repository of its own
        // inside, which nobody looks into.
        let changed = |path: &str| {
            let meta = std::fs::symlink_metadata(self.top.join(path));
            path.ends_with('/') || meta.map_or_else(|_| then.contains(path), |meta| meta.ctime() as f64 * 1000.0 + meta.ctime_nsec() as f64 / 1e6 >= began)
        };
        let named: BTreeSet<String> = restored.left_out.drain(..).chain(restored.before.left.iter().chain(&then).filter(|path| self.holds(path) && !stayed.contains(*path) && changed(path)).cloned()).collect();
        restored.left_out = named.into_iter().collect();
        stayed.retain(|path| !restored.left_out.contains(path));
        stayed.extend(restored.kept_as_they_are);
        restored.kept_as_they_are = stayed.into_iter().collect();
        restored
    }

    /// What the chain of `conversation` says of each checkpoint of `trees`
    /// it still keeps.
    fn records(&self, conversation: &str, trees: &HashSet<&str>) -> Result<HashMap<String, Record>, String> {
        let name = super::ref_name(conversation).ok_or("That conversation cannot have checkpoints.")?;
        let Ok(listed) = self.git(&["log", "--no-show-signature", "--first-parent", "-z", "--format=%H %T", &name], &[], None) else { return Ok(HashMap::new()) };
        let mut found: HashMap<String, String> = HashMap::new();
        for line in listed.split(|&b| b == 0) {
            let text = String::from_utf8_lossy(line);
            if let Some((commit, tree)) = text.trim().split_once(' ')
                && trees.contains(tree)
            {
                // The newest that says something of it.
                found.entry(tree.to_owned()).or_insert_with(|| commit.to_owned());
            }
        }
        let (trees, commits): (Vec<String>, Vec<String>) = found.into_iter().unzip();
        Ok(trees.into_iter().zip(self.messages(&commits)?.iter().map(|message| Record::read(message))).collect())
    }
}

#[cfg(test)]
mod tests;

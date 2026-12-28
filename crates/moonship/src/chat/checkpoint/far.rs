//! The code of a conversation on its way to another computer (0.51): the
//! commit it stands at with all before it, what is staged, and its files as
//! they are, changed and new ones too, in one bundle, which Git writes there
//! and checks here. On both ends it stands under names of Moonship's own
//! meanwhile, which go again: no branch, no index and no file of the person's
//! is another before all of it is there.
//!
//! Then it is laid into a work tree: the one that has its branch, where that
//! holds nothing which is not in what comes, or one that was just made for it.
use super::*;

/// Where the commit stands that the code is at, on its way.
const REFS: &str = "refs/moonship/carried/";
/// Git packs and takes in a whole history at most.
const TAKES: Duration = Duration::from_secs(900);
/// How many of its newest commits a repository tells of.
const TIPS: usize = 400;

/// What an unfinished merge or its like leaves in the Git folder.
const UNDER_WAY: [&str; 7] = ["MERGE_HEAD", "CHERRY_PICK_HEAD", "REVERT_HEAD", "BISECT_LOG", "rebase-merge", "rebase-apply", "sequencer"];

/// The code of a work tree, as another repository can take it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Code {
    /// The commit it is at, and the branch that has it: none of a work tree
    /// without one.
    pub head: String,
    pub branch: String,
    /// The branch of the server that it follows, by its name there, and the
    /// commit that has as far as is known: none where it was not sent yet.
    pub follows: String,
    pub sent: Option<String>,
    /// Its files as they are, as a tree, and those that are staged, where
    /// that is something else than its commit has.
    pub files: String,
    pub staged: Option<String>,
    /// The files that are not in it: too large, unreadable, a repository of
    /// their own, or left out as a person said. And whether all new ones are.
    pub left: Vec<String>,
    pub new_left: bool,
}

/// A work tree as the code went from it. Where it comes back, and that is still
/// as it was, all in it is in what comes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Stood {
    pub folder: PathBuf,
    pub head: String,
    /// All its files, also those that a person had stay; and those, by name.
    pub files: String,
    pub staged: Option<String>,
    pub kept: Vec<String>,
}

/// Where the code can be laid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// The work tree that has its branch.
    There(PathBuf),
    /// A new one, on this branch: one that is not there yet, or that has
    /// nothing which is not in what comes. Then it goes on from there.
    New { branch: String, there: Option<String> },
}

/// Its names in a repository, for as long as it is on its way.
struct Way<'a>(&'a Repo, &'a str);

impl Drop for Way<'_> {
    fn drop(&mut self) {
        self.0.over(self.1);
    }
}

impl Repo {
    /// The top of its work tree.
    pub fn top(&self) -> &Path {
        &self.top
    }

    /// Whether only its newest commits are here.
    pub fn shallow(&self) -> bool {
        self.text(&["rev-parse", "--is-shallow-repository"], &[]).is_ok_and(|told| told == "true")
    }

    /// The commit all of it began with: of several one.
    pub fn first(&self) -> Option<String> {
        let told = self.text(&["rev-list", "--max-parents=0", "HEAD"], &[]).ok()?;
        told.lines().next_back().filter(|first| object_id(first)).map(str::to_owned)
    }

    /// Whether `commit` is here.
    pub fn knows(&self, commit: &str) -> bool {
        !self.known(&[commit.to_owned()]).is_empty()
    }

    /// Why its code cannot go to another computer as it stands, if so.
    pub fn can_go(&self) -> Result<String, String> {
        let head = self.head().ok_or("Nothing is committed in this repository yet. Commit once, then it can go.")?;
        if UNDER_WAY.iter().any(|name| self.git_dir.join(name).symlink_metadata().is_ok()) {
            return Err("Finish or abort the merge or rebase here first.".into());
        }
        if self.git(&["ls-files", "--unmerged", "-z"], &[], None).is_ok_and(|told| !told.is_empty()) {
            return Err("Some files here have conflicts. Settle them first.".into());
        }
        if self.text(&["config", "--get", "extensions.partialClone"], &[]).is_ok_and(|v| !v.is_empty()) {
            return Err("This repository is a partial clone, so not all of it is on this computer.".into());
        }
        Ok(head)
    }

    /// The branch HEAD is on; empty without one.
    pub fn branch(&self) -> String {
        self.text(&["symbolic-ref", "--quiet", "--short", "HEAD"], &[]).unwrap_or_default()
    }

    /// The branch of the server that `branch` follows, by its name there.
    fn follows(&self, branch: &str) -> String {
        let told = Some(branch).filter(|branch| !branch.is_empty()).and_then(|branch| self.text(&["config", "--get", &format!("branch.{branch}.merge")], &[]).ok());
        told.and_then(|name| name.strip_prefix("refs/heads/").map(str::to_owned)).unwrap_or_default()
    }

    /// The commit that `branch` has on its server, as far as is known here.
    fn sent(&self, branch: &str) -> Option<String> {
        self.text(&["rev-parse", "--verify", "-q", &format!("{branch}@{{upstream}}^{{commit}}")], &[]).ok().filter(|sent| !branch.is_empty() && object_id(sent))
    }

    /// The newest commits of its branches and of the servers', for another to
    /// leave out what is here already.
    pub fn tips(&self) -> Vec<String> {
        let told = self.text(&["for-each-ref", "--sort=-committerdate", &format!("--count={TIPS}"), "--format=%(objectname)", "refs/heads", "refs/remotes"], &[]).unwrap_or_default();
        let mut tips: Vec<String> = told.lines().filter(|line| object_id(line)).map(str::to_owned).collect();
        tips.dedup();
        tips
    }

    /// Those of `commits` that are here.
    fn known(&self, commits: &[String]) -> Vec<String> {
        let asked: String = commits.iter().filter(|commit| object_id(commit)).map(|commit| format!("{commit}\n")).collect();
        let told = if asked.is_empty() { Ok(Vec::new()) } else { self.git(&["cat-file", "--batch-check"], &[], Some(asked.as_bytes())) };
        String::from_utf8_lossy(&told.unwrap_or_default()).lines().filter_map(|line| Some(line.split_once(" commit ")?.0.to_owned())).collect()
    }

    /// Writes its code into the new file `into`, named `name` on its way, but
    /// for the files `without` and for what a repository with the commits `has`
    /// has already.
    pub fn pack(&self, name: &str, without: &[String], has: &[String], into: &Path) -> Result<(Code, Stood), String> {
        const FAILED: &str = "Git could not pack the code.";
        let head = self.can_go()?;
        let mut taken = self.snapshot()?;
        let staged = self.staged(&head)?;
        let stood = Stood { folder: self.top.clone(), head: head.clone(), files: taken.tree.clone(), staged: staged.clone(), kept: without.to_vec() };
        if !without.is_empty() {
            taken.tree = self.without(&taken.tree, without)?;
            taken.left.extend(without.iter().cloned());
        }
        let branch = self.branch();
        let _way = Way(self, name);
        self.over(name);
        if let Some(tree) = &staged {
            self.keep(name, &Taken { tree: tree.clone(), head: Some(head.clone()), ..Taken::default() }, "staged")?;
        }
        self.keep(name, &taken, "files")?;
        self.git(&["-c", "core.logAllRefUpdates=false", "update-ref", &format!("{REFS}{name}"), &head], &[], None)?;
        let into = into.to_str().ok_or(FAILED)?;
        let has = self.known(has);
        let names = [ref_name(name).ok_or(FAILED)?, format!("{REFS}{name}")];
        let mut args = vec!["bundle", "create", into, &names[0], &names[1]];
        if !has.is_empty() {
            args.push("--not");
            args.extend(has.iter().map(String::as_str));
        }
        run(&self.top, &args, &[], None, TAKES).map_err(|_| FAILED)?;
        Ok((Code { follows: self.follows(&branch), sent: self.sent(&branch), head, branch, files: taken.tree, staged, left: taken.left, new_left: taken.new_left }, stood))
    }

    /// What is staged, as a tree, where that is not what `head` has. A copy of
    /// the index is asked: Git writes into the one it is asked about.
    fn staged(&self, head: &str) -> Result<Option<String>, String> {
        let index = Scratch::index(&self.git_dir.join("index"))?;
        let tree = self.text(&["write-tree"], &[("GIT_INDEX_FILE", &index.0)])?;
        Ok(Some(tree).filter(|tree| object_id(tree) && Some(tree) != self.tree_of(head).as_ref()))
    }

    fn tree_of(&self, commit: &str) -> Option<String> {
        self.text(&["rev-parse", "--verify", "-q", &format!("{commit}^{{tree}}")], &[]).ok().filter(|tree| object_id(tree))
    }

    /// The tree `tree` without the files `paths`.
    fn without(&self, tree: &str, paths: &[String]) -> Result<String, String> {
        let index = Scratch::new()?;
        let env = [("GIT_INDEX_FILE", index.0.as_path())];
        self.git(&["read-tree", tree], &env, None)?;
        let asked: Vec<u8> = paths.iter().flat_map(|path| path.bytes().chain([0])).collect();
        self.git(&["update-index", "--force-remove", "-z", "--stdin"], &env, Some(&asked))?;
        self.text(&["write-tree"], &env)
    }

    /// Takes in what [`Repo::pack`] wrote into `bundle`, once Git found that
    /// it is whole and goes with what is here. It stands under `name` until
    /// [`Repo::over`].
    pub fn unpack(&self, name: &str, bundle: &Path, code: &Code) -> Result<(), String> {
        const FAILED: &str = "Git could not take in the code that came. Nothing was changed.";
        let bundle = bundle.to_str().ok_or(FAILED)?;
        let chain = ref_name(name).ok_or(FAILED)?;
        run(&self.top, &["bundle", "verify", bundle], &[], None, TAKES).map_err(|_| "The code does not fit the repository there. Fetch there first, then try again.")?;
        self.over(name);
        // Git leaves a commit out of what is packed that is known here.
        let names = [chain, format!("{REFS}{name}")];
        let heads = run(&self.top, &["bundle", "list-heads", bundle], &[], None, TAKES).map_err(|_| FAILED)?;
        let heads = String::from_utf8_lossy(&heads);
        let came: Vec<String> = names.iter().filter(|name| heads.lines().any(|line| line.split_once(' ').is_some_and(|(_, head)| head == *name))).map(|name| format!("+{name}:{name}")).collect();
        let mut args = vec!["-c", "core.logAllRefUpdates=false", "fetch", "--quiet", "--no-tags", "--no-write-fetch-head", "--no-recurse-submodules", bundle];
        args.extend(came.iter().map(String::as_str));
        // Git is let read this one file, and asks no server.
        let whole = !came.is_empty() && run(&self.top, &args, &[("GIT_ALLOW_PROTOCOL", Path::new("file"))], None, TAKES).is_ok() && self.knows(&code.head) && self.has(&code.files) && code.staged.as_ref().is_none_or(|staged| self.has(staged));
        if whole {
            return Ok(());
        }
        self.over(name);
        Err(FAILED.into())
    }

    /// Lets go of what stands under `name`.
    pub fn over(&self, name: &str) {
        let _ = self.forget(name);
        let _ = self.git(&["update-ref", "-d", &format!("{REFS}{name}")], &[], None);
    }

    /// Whether `commit` is in what `of` has behind it, or is that.
    fn behind(&self, commit: &str, of: &str) -> bool {
        commit == of || self.git(&["merge-base", "--is-ancestor", commit, of], &[], None).is_ok()
    }

    /// Where `code`, which is here by now, goes: into the work tree that has
    /// its branch, where that `rests` and holds nothing which is not in it; as
    /// that branch in a new one, where nobody has it checked out and it is all
    /// in what comes; else as a branch of another name. What stood here as it
    /// went is in it, too: `stood`.
    pub fn finds_place(&self, code: &Code, stood: impl Fn(&Path) -> Option<Stood>, mut rests: impl FnMut(&Path) -> bool) -> Place {
        let tip = |branch: &str| self.text(&["rev-parse", "--verify", "-q", &format!("refs/heads/{branch}^{{commit}}")], &[]).ok().filter(|tip| object_id(tip));
        let free = |branch: &str| !branch.is_empty() && self.git(&["check-ref-format", "--branch", branch], &[], None).is_ok();
        if free(&code.branch) {
            match tip(&code.branch) {
                None => return Place::New { branch: code.branch.clone(), there: None },
                Some(tip) if self.behind(&tip, &code.head) => match self.checked_out(&code.branch) {
                    None => return Place::New { branch: code.branch.clone(), there: Some(tip) },
                    Some(folder) if rests(&folder) && self.takes(&folder, &tip, stood(&folder)) => return Place::There(folder),
                    Some(_) => {}
                },
                Some(_) => {}
            }
        }
        // Another name for the same: the first that nothing here has.
        let base = if free(&code.branch) { code.branch.as_str() } else { "" };
        let branch = (2..100).map(|n| format!("{base}-{n}")).find(|name| !base.is_empty() && tip(name).is_none()).unwrap_or_default();
        Place::New { branch, there: None }
    }

    /// The work tree that has `branch` checked out.
    fn checked_out(&self, branch: &str) -> Option<PathBuf> {
        let told = self.text(&["worktree", "list", "--porcelain", "-z"], &[]).ok()?;
        let named = format!("branch refs/heads/{branch}");
        let one = told.split("\0\0").find(|one| one.split('\0').any(|line| line == named))?;
        one.split('\0').find_map(|line| line.trim_start_matches('\n').strip_prefix("worktree ")).map(PathBuf::from).filter(|folder| folder.is_absolute())
    }

    /// Whether the work tree in `folder`, which is at `tip`, has nothing of its
    /// own: all is committed, or as it was as the code went from here.
    fn takes(&self, folder: &Path, tip: &str, stood: Option<Stood>) -> bool {
        let Some(there) = Repo::of(folder).filter(|there| there.can_go().as_deref() == Ok(tip)) else { return false };
        if there.git(&["status", "--porcelain", "--untracked-files=normal", "--ignore-submodules=none"], &[], None).is_ok_and(|told| told.is_empty()) {
            return true;
        }
        stood.is_some_and(|stood| there.stands_as(&stood))
    }

    /// How its work tree stands now, with the files `kept` in it that are in
    /// nothing that goes. What a checkpoint leaves out is not told of.
    pub fn stands(&self, kept: &[String]) -> Result<Stood, String> {
        let head = self.can_go()?;
        Ok(Stood { folder: self.top.clone(), files: self.snapshot()?.tree, staged: self.staged(&head)?, head, kept: kept.to_vec() })
    }

    /// Whether it still stands as it did.
    pub fn stands_as(&self, stood: &Stood) -> bool {
        self.stands(&stood.kept).is_ok_and(|now| (now.head, now.files, now.staged) == (stood.head.clone(), stood.files.clone(), stood.staged.clone()))
    }

    /// Makes the repository in the new folder `folder`, for code that comes: on
    /// `branch`, where that has one, and with `url` for its server.
    pub fn begun(folder: &Path, branch: &str, url: Option<&str>) -> Result<Repo, String> {
        let failed = |why: String| format!("Its repository could not be made there ({why}).");
        let above = folder.parent().ok_or_else(|| failed("no folder is above it".into()))?;
        std::fs::create_dir_all(above).and_then(|()| std::fs::create_dir(folder)).map_err(|e| failed(e.to_string()))?;
        let make = || {
            run(folder, &["init", "-q"], &[], None, SHORT)?;
            if !branch.is_empty() {
                run(folder, &["symbolic-ref", "HEAD", &format!("refs/heads/{branch}")], &[], None, SHORT)?;
            }
            if let Some(url) = url {
                run(folder, &["remote", "add", "--", "origin", url], &[], None, SHORT)?;
            }
            Repo::of(folder).ok_or_else(|| "no work tree came of it".to_owned())
        };
        make().map_err(|why| {
            let _ = std::fs::remove_dir_all(folder);
            failed(why)
        })
    }

    /// Puts one that was just made at the commit of `code`, which is here by
    /// now: its branch, and what the server has of that. Its files come with
    /// [`Repo::land`].
    pub fn begins_at(&self, code: &Code) -> Result<(), String> {
        let at = if code.branch.is_empty() { "HEAD".to_owned() } else { format!("refs/heads/{}", code.branch) };
        self.git(&["update-ref", "--no-deref", &at, &code.head], &[], None)?;
        self.git(&["read-tree", &code.head], &[], None)?;
        if !code.branch.is_empty() && !code.follows.is_empty() {
            self.follow_as(&code.branch, code);
        }
        Ok(())
    }

    /// Frees the name `branch`, which is at `tip`, for the work tree that is
    /// made with it where the code is; or gives it back.
    pub fn frees(&self, branch: &str, tip: &str) -> bool {
        self.git(&["update-ref", "-d", &format!("refs/heads/{branch}"), tip], &[], None).is_ok()
    }

    pub fn gives_back(&self, branch: &str, tip: &str) {
        let _ = self.git(&["update-ref", &format!("refs/heads/{branch}"), tip, &zero_id(tip)], &[], None);
    }

    /// Lays `code`, which stands here under `name`, in the work tree `folder`,
    /// which takes it or was just made at its commit: what it is at, then its
    /// files, each byte for byte as it was, and last what was staged. What was
    /// `kept` here as it went stays. The files of it that could not be written
    /// are answered.
    pub fn land(&self, name: &str, folder: &Path, code: &Code, kept: &[String]) -> Result<Vec<String>, String> {
        let record = self.record(name, &code.files).ok_or(LOST)?;
        let there = Repo::of(folder).ok_or("Git finds no work tree there.")?;
        let at = there.can_go()?;
        let mut now = there.snapshot()?;
        now.left.extend(kept.iter().cloned());
        // All that can fail comes before the first change.
        let going = there.ready(&code.files, &record, now, None, true)?;
        if at != code.head {
            there.git(&["update-ref", "-m", "moonship: goes on here", "HEAD", &code.head, &at], &[], None)?;
        }
        let restored = there.go(going);
        if at != code.head || there.staged(&code.head)? != code.staged {
            there.git(&["read-tree", code.staged.as_deref().unwrap_or(&code.head)], &[], None)?;
        }
        // Git looks at each file once more now, and not with the next status.
        let _ = run(&there.top, &["update-index", "-q", "--refresh"], &[], None, LONG);
        let mut not: Vec<String> = restored.failed.into_iter().chain(restored.kept_as_they_are).chain(restored.unnamed).collect();
        not.sort();
        not.dedup();
        Ok(not)
    }

    /// Has `branch`, which was just made here, follow the one on the server that
    /// the code's did. Where nobody fetched that here yet it is known to be
    /// where the other computer knew it.
    pub fn follow_as(&self, branch: &str, code: &Code) {
        let remotes = self.text(&["remote"], &[]).unwrap_or_default();
        let has = |remote: &str| self.git(&["rev-parse", "--verify", "-q", &format!("refs/remotes/{remote}/{}", code.follows)], &[], None).is_ok();
        let Some(origin) = remotes.lines().find(|name| *name == "origin").or(remotes.lines().next()).filter(|_| !code.follows.is_empty()) else { return };
        let known = std::iter::once(origin).chain(remotes.lines()).find(|remote| has(remote));
        let remote = match (known, code.sent.as_deref().filter(|sent| self.knows(sent))) {
            (Some(remote), _) => remote,
            (None, Some(sent)) => {
                let name = format!("refs/remotes/{origin}/{}", code.follows);
                let _ = self.git(&["-c", "core.logAllRefUpdates=false", "update-ref", &name, sent, &zero_id(sent)], &[], None);
                origin
            }
            (None, None) => return,
        };
        let _ = self.git(&["branch", "--quiet", &format!("--set-upstream-to={remote}/{}", code.follows), branch], &[], None);
    }
}

#[cfg(test)]
mod tests;

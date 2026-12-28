//! What was done around an answer, as far as that tells which file a name it
//! shortened is of: the files that the steps before it read and changed,
//! those their commands name, and the folders these commands worked in.

use super::looks::far;
use crate::chat::js::J;
use std::cell::OnceCell;
use std::collections::HashMap;
use std::fs::File;
use std::os::unix::fs::FileExt;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

/// How many steps around an answer are looked at, the nearest first; how much
/// of a command is read; and how many of the folders are looked in.
pub const STEPS: usize = 300;
const COMMAND: usize = 4 << 10;
const FOLDERS: usize = 4;

/// A step, as far as it tells of files; or a turn, of those that changed in
/// it, also by a command that names none.
#[derive(Debug, Default)]
pub struct Did {
    verb: String,
    what: String,
    /// The folder it began in, where its agent tells one.
    here: Option<String>,
}

impl Did {
    pub fn of(item: &J, here: Option<&str>) -> Did {
        let text = |key: &str| item.str(key).unwrap_or_default();
        let here = here.filter(|here| here.starts_with('/')).map(str::to_owned);
        if item.str("kind") == Some("turn") {
            let named = |of: &J| of.arr("named").iter().filter_map(|file| file.str("path").map(str::to_owned)).collect::<Vec<_>>();
            let mut all = named(item);
            for other in item.get("checkpoint").map(|checkpoint| checkpoint.arr("others")).unwrap_or_default() {
                all.extend(other.str("folder").into_iter().flat_map(|folder| named(other).into_iter().map(move |path| format!("{folder}/{path}"))));
            }
            return Did { verb: "edit".into(), what: all.join("\n"), here };
        }
        // What was refused, waits for a yes or was stopped may never have run:
        // nobody opened its folder then, and nor does a look for a name.
        let ran = match item.str("state") {
            Some("refused") => false,
            Some("doing" | "stopped") => text("verb") == "agent" || item.flag("background"),
            _ => true,
        };
        if !ran {
            return Did::default();
        }
        let mut what = text("what").to_owned();
        // The files of one change to several stand apart in its diff alone.
        if text("verb") == "edit" && what.contains(", ") {
            let changes: Vec<&str> = text("diff").lines().filter_map(|line| line.strip_prefix("+++ b/")).collect();
            if changes.len() > 1 {
                what = changes.join("\n");
            }
        }
        if text("verb") == "run" {
            what.truncate((0..=what.len().min(COMMAND)).rev().find(|&end| what.is_char_boundary(end)).unwrap_or(0));
        }
        Did { verb: text("verb").to_owned(), what, here }
    }
}

/// A step around an answer: as it is in memory, or where the journal of the
/// conversation has it.
#[derive(Debug, Clone)]
pub enum Step {
    Known(Arc<Did>),
    Kept((u64, u32), Option<String>),
}

/// The steps around an answer, the nearest first: those of its own turn, and
/// of the turns before it. The folder the turn began in, where it is told.
#[derive(Debug, Default)]
pub struct Around {
    pub own: Vec<Step>,
    pub before: Vec<Step>,
    pub here: Option<String>,
}

/// The journal of the conversation, and what of it was read for a request:
/// answers beside each other have the same steps around them.
#[derive(Debug, Default)]
pub struct Steps {
    pub journal: Option<File>,
    read: HashMap<u64, Option<Arc<Did>>>,
}

impl Steps {
    pub fn new(journal: Option<File>) -> Steps {
        Steps { journal, read: HashMap::new() }
    }

    fn did(&mut self, step: &Step) -> Option<Arc<Did>> {
        let ((from, long), here) = match step {
            Step::Known(did) => return Some(did.clone()),
            Step::Kept(place, here) => (*place, here.as_deref()),
        };
        let journal = &self.journal;
        let read = || {
            let mut line = vec![0; long as usize];
            journal.as_ref()?.read_exact_at(&mut line, from).ok()?;
            Some(Arc::new(Did::of(&J::parse(std::str::from_utf8(&line).ok()?)?, here)))
        };
        self.read.entry(from).or_insert_with(read).clone()
    }
}

/// What was done around an answer, once all of it is read.
#[derive(Debug, Default)]
pub struct Worked {
    own: Vec<Arc<Did>>,
    before: Vec<Arc<Did>>,
    /// Where its agent works, and where its commands begin.
    folder: PathBuf,
    here: PathBuf,
    home: Option<PathBuf>,
    folders: OnceCell<Vec<PathBuf>>,
}

impl Worked {
    /// Reads what is not in memory: none of it is on the program's loop.
    pub fn of(around: &Around, steps: &mut Steps, folder: &str, home: Option<&Path>) -> Worked {
        let mut all = |around: &[Step]| around.iter().filter_map(|step| steps.did(step)).collect();
        let (own, before) = (all(&around.own), all(&around.before));
        let here = around.here.as_deref().filter(|here| here.starts_with('/')).unwrap_or(folder);
        Worked { own, before, folder: folder.into(), here: here.into(), home: home.map(Path::to_owned), folders: OnceCell::new() }
    }

    /// Whether another agent worked for it in the turn of the answer, or
    /// before.
    pub fn asked_others(&self) -> bool {
        self.own.iter().chain(&self.before).any(|did| did.verb == "agent")
    }

    /// The files that the answer's own turn read, changed or named in a
    /// command, or the turns before it, of those that `said` is the end of,
    /// the last first: those that are still `there`.
    pub fn touched(&self, said: &str, own: bool, mut there: impl FnMut(&Path) -> bool) -> Vec<PathBuf> {
        let mut all: Vec<PathBuf> = Vec::new();
        for did in if own { &self.own } else { &self.before } {
            for places in self.touches(did, said) {
                all.extend(places.into_iter().find(|path| there(path)).filter(|path| !all.contains(path)));
            }
        }
        all
    }

    /// Of each such file the places it can be at: what a command names is in
    /// the last folder it went to, or where it began, which only a look tells.
    fn touches(&self, did: &Did, said: &str) -> Vec<Vec<PathBuf>> {
        let home = self.home.as_deref();
        match did.verb.as_str() {
            "read" | "edit" => did.what.lines().filter(|path| ends(path, said)).map(|path| vec![into(&self.folder, path, home)]).collect(),
            "run" if did.what.contains(said) => {
                let named = mentions(&did.what, said);
                let mut from = if named.is_empty() { Vec::new() } else { self.went(did) };
                from.extend([self.begins(did), self.folder.clone()]);
                named.iter().map(|path| from.iter().map(|from| into(from, path, home)).collect()).collect()
            }
            _ => Vec::new(),
        }
    }

    fn begins(&self, did: &Did) -> PathBuf {
        did.here.as_ref().map_or_else(|| self.here.clone(), PathBuf::from)
    }

    /// The folders a step's command went to, the last first.
    fn went(&self, did: &Did) -> Vec<PathBuf> {
        let mut at = Some(self.begins(did));
        let mut all = Vec::new();
        for goes in goes(&did.what, 0) {
            let to = match (&goes, &at) {
                (Goes::Nowhere, _) => None,
                (Goes::To(to) | Goes::Git(to), Some(at)) => Some(into(at, to, self.home.as_deref())),
                (Goes::To(to) | Goes::Git(to), None) => Some(to).filter(|to| to.starts_with(['/', '~'])).map(|to| into(Path::new("/"), to, self.home.as_deref())),
            };
            all.extend(to.clone());
            if !matches!(goes, Goes::Git(_)) {
                at = to;
            }
        }
        all.reverse();
        all
    }

    /// The folders that were worked in beside the chat's own, the last first,
    /// as they were named: few of them, as each is looked in, and none that
    /// is on another computer.
    pub fn folders(&self) -> &[PathBuf] {
        self.folders.get_or_init(|| {
            let mut all: Vec<PathBuf> = Vec::new();
            let begun = self.own.iter().chain(&self.before).flat_map(|did| {
                let went = if did.verb == "run" { self.went(did) } else { Vec::new() };
                went.into_iter().chain(did.here.clone().map(PathBuf::from))
            });
            for folder in begun.chain([self.here.clone()]) {
                if folder != self.folder && !all.contains(&folder) && !far(&folder) {
                    all.push(folder);
                }
                if all.len() == FOLDERS {
                    break;
                }
            }
            all
        })
    }
}

/// Whether `path` is what `said` names in part: by its name alone, or with
/// folders before it.
pub fn ends(path: &str, said: &str) -> bool {
    path.strip_suffix(said).is_some_and(|before| before.is_empty() || before.ends_with('/'))
}

/// `path` from `from`, in one line of folders.
pub fn into(from: &Path, path: &str, home: Option<&Path>) -> PathBuf {
    let whole = match (path.strip_prefix('~'), home) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with('/') => home.join(rest.trim_start_matches('/')),
        _ => from.join(path),
    };
    let mut plain = PathBuf::new();
    for part in whole.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => drop(plain.pop()),
            part => plain.push(part),
        }
    }
    plain
}

/// The paths a command names that end with `said`.
fn mentions<'c>(command: &'c str, said: &str) -> Vec<&'c str> {
    let apart = |c: char| c.is_whitespace() || "'\"`=:,;|&<>(){}$*?!".contains(c);
    let one = |at: usize| {
        let from = command[..at].rfind(apart).map_or(0, |before| before + command[before..].chars().next().map_or(1, char::len_utf8));
        let end = at + said.len();
        let over = command[end..].chars().next().is_none_or(|c| apart(c) || c == '#');
        Some(&command[from..end]).filter(|path| over && ends(path, said))
    };
    let mut all: Vec<&str> = command.match_indices(said).filter_map(|(at, _)| one(at)).collect();
    all.dedup();
    all
}

/// Where a command goes on its way.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Goes {
    /// With `cd`: what comes after it runs there.
    To(String),
    /// Git alone is told to work there.
    Git(String),
    /// To a folder that only the shell knows.
    Nowhere,
}

/// A word of a command: what it says, and whether the shell makes something
/// else of it first.
#[derive(Debug, Default)]
struct Word {
    text: String,
    made: bool,
}

/// How deep a shell in a shell is read.
const DEEPEST: usize = 3;

/// The folders that `command` goes to, in its order, also through
/// `sh -c "…"`. What a here-document holds is no command, and where it ends
/// only the shell can say: nothing after one is read.
fn goes(command: &str, deep: usize) -> Vec<Goes> {
    let mut all = Vec::new();
    // Nearly every command has none, and need not be taken apart.
    if deep > DEEPEST || !(command.contains("cd") || command.contains("pushd") || command.contains("-C")) {
        return all;
    }
    let (mut words, mut word): (Vec<Word>, Option<Word>) = (Vec::new(), None);
    let mut chars = command.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '<' if chars.peek() == Some(&'<') => {
                chars.next();
                if chars.peek() != Some(&'<') {
                    break;
                }
                chars.next();
                words.extend(word.take());
            }
            '#' if word.is_none() => while chars.next_if(|c| *c != '\n').is_some() {},
            ' ' | '\t' => words.extend(word.take()),
            ';' | '&' | '|' | '(' | ')' | '\n' => {
                words.extend(word.take());
                all.extend(one(&std::mem::take(&mut words), deep));
            }
            '\\' => match chars.next() {
                Some('\n') | None => {}
                Some(c) => word.get_or_insert_default().text.push(c),
            },
            '\'' | '"' => {
                let word = word.get_or_insert_default();
                // A quoted `~` is a folder of that name.
                word.made |= word.text.is_empty() && chars.peek() == Some(&'~');
                while let Some(next) = chars.next().filter(|next| *next != c) {
                    match next {
                        '\\' if c == '"' && chars.peek().is_some_and(|next| "\"\\$`".contains(*next)) => word.text.extend(chars.next()),
                        '$' | '`' if c == '"' => {
                            word.made = true;
                            word.text.push(next);
                        }
                        next => word.text.push(next),
                    }
                }
            }
            c => {
                let word = word.get_or_insert_default();
                word.made |= "$`*?[{".contains(c);
                word.text.push(c);
            }
        }
    }
    words.extend(word);
    all.extend(one(&words, deep));
    all
}

/// What one command of a line goes to.
fn one(words: &[Word], deep: usize) -> Vec<Goes> {
    let names = |word: &Word| word.text.split_once('=').is_some_and(|(name, _)| !name.is_empty() && name.chars().all(|c| c == '_' || c.is_ascii_alphanumeric()));
    let before = |word: &&Word| names(word) || matches!(word.text.as_str(), "env" | "time" | "command" | "builtin" | "exec" | "then" | "do" | "else" | "{" | "!");
    let words = &words[words.iter().take_while(before).count()..];
    let Some((program, rest)) = words.split_first() else { return Vec::new() };
    let text = |word: &Word| if word.made { None } else { Some(word.text.clone()) };
    match program.text.rsplit('/').next().unwrap_or_default() {
        "cd" | "pushd" => {
            let mut rest = rest.iter().skip_while(|word| matches!(word.text.as_str(), "-L" | "-P" | "-e" | "-@" | "-q")).peekable();
            rest.next_if(|word| word.text == "--");
            vec![match rest.next() {
                None => Goes::To("~".into()),
                Some(word) if word.text == "-" => Goes::Nowhere,
                Some(word) => text(word).map_or(Goes::Nowhere, Goes::To),
            }]
        }
        "git" => {
            let (mut rest, mut to) = (rest.iter(), None::<PathBuf>);
            while let Some(option) = rest.next().filter(|word| word.text.starts_with('-')) {
                match option.text.as_str() {
                    // One after another begins where that one leads.
                    "-C" => match rest.next().and_then(text) {
                        Some(next) => to = Some(to.unwrap_or_default().join(next)),
                        None => return Vec::new(),
                    },
                    "-c" | "--git-dir" | "--work-tree" | "--namespace" | "--config-env" | "--attr-source" => drop(rest.next()),
                    _ => {}
                }
            }
            to.map(|to| Goes::Git(to.to_string_lossy().into_owned())).into_iter().collect()
        }
        "sh" | "bash" | "zsh" | "dash" | "ksh" => {
            // `-o` takes a word of its own: what runs then is another one.
            let runs = |word: &Word| !word.text.starts_with("--") && word.text.contains('c') && !word.text.contains(['o', 'O']);
            let options = rest.iter().take_while(|word| word.text.starts_with('-') && word.text != "--").count();
            let Some(at) = rest[..options].iter().position(runs) else { return Vec::new() };
            let mut script = rest[at + 1..].iter().skip_while(|word| word.text.starts_with('-'));
            script.next().map(|script| goes(&script.text, deep + 1)).unwrap_or_default()
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(item: J, here: Option<&str>) -> Step {
        Step::Known(Arc::new(Did::of(&item, here)))
    }

    fn step(verb: &str, what: &str) -> Step {
        known(J::obj().with("verb", verb).with("what", what), None)
    }

    /// What a turn with these steps, the last first, says of the chat in
    /// `/w/orbit`.
    fn worked(own: Vec<Step>, before: Vec<Step>, here: Option<&str>) -> Worked {
        Worked::of(&Around { own, before, here: here.map(str::to_owned) }, &mut Steps::default(), "/w/orbit", Some(Path::new("/home/ada")))
    }

    #[test]
    fn the_folders_commands_go_to_are_read_as_the_shell_reads_them_the_last_first() {
        let folders = |commands: &[&str]| {
            let all = worked(commands.iter().rev().map(|command| step("run", command)).collect(), vec![], None);
            all.folders().iter().map(|folder| folder.display().to_string()).collect::<Vec<_>>().join(" ; ")
        };
        for (commands, wanted) in [
            (&["cd /w/server && npm test"][..], "/w/server"),
            (&["cd ../server && git diff", "git status", "cd /w/docs; ls"], "/w/docs ; /w/server"),
            // From where the one before in the line went.
            (&["cd /w/server && cd api && ls"], "/w/server/api ; /w/server"),
            (&["cd '/w/my server' && ls", "cd /w/a\\ b; ls", "cd \"/w/x\"/y && ls"], "/w/x/y ; /w/a b ; /w/my server"),
            (&["bash -lc \"cd /w/one && ls\"", "sh -cl 'cd \"/w/two\"; ls'", "zsh -lc -- 'cd /w/three'"], "/w/three ; /w/two ; /w/one"),
            (&["cd && ls", "cd ~/notes", "cd -- /w/a"], "/w/a ; /home/ada/notes ; /home/ada"),
            (&["git -C /w/server log --stat", "GIT_PAGER=cat git -c core.pager=cat -C ../docs diff", "git -C /w -C web status"], "/w/web ; /w/docs ; /w/server"),
            (&["if true; then cd /w/server; fi", "time cd /w/docs", "(cd /w/web && make)"], "/w/web ; /w/docs ; /w/server"),
            // It works in its own folder.
            (&["cd /w/orbit && ls", "ls"], ""),
            // Only the shell knows these, a quoted `~` is a name, and what stands in a
            // remark or in a text is no command.
            (&["cd $HERE && cd api", "cd - && ls", "cd \"$(git rev-parse --show-toplevel)\"", "cd /w/{a,b}"], ""),
            (&["ls # cd /w/a", "echo 'cd /w/b'", "cat <<EOF\ncd /w/c\nEOF", "bash -co 'cd /w/d'", "git log -C /w/e", "cdk deploy /w/f"], ""),
            (&["cat <<< x; cd /w/server\npwd", "cd '~/quoted'"], "/w/server"),
            // As many as are looked in.
            (&["cd /1", "cd /2", "cd /3", "cd /4", "cd /5"], "/5 ; /4 ; /3 ; /2"),
        ] {
            assert_eq!(folders(commands), wanted, "{commands:?}");
        }
        // A shell that stayed where an earlier turn went, and a step whose
        // agent says where it began.
        assert_eq!(worked(vec![step("run", "cd api && ls")], vec![], Some("/w/server")).folders(), [Path::new("/w/server/api"), Path::new("/w/server")]);
        let agent = || J::obj().with("verb", "agent");
        let worked = worked(vec![known(agent(), Some("/w/copy")), known(agent(), Some("?toolu_1"))], vec![], None);
        assert_eq!((worked.folders(), worked.asked_others()), (&["/w/copy".into()][..], true));
    }

    #[test]
    fn a_folder_is_not_opened_of_a_command_that_never_ran_nor_one_of_another_computer() {
        let folders = |state: &str, more: &str, command: &str| {
            let item = J::parse(&format!(r#"{{"verb":"run","what":"{command}","state":"{state}"{more}}}"#)).unwrap();
            worked(vec![known(item, None)], vec![], None).folders().iter().map(|folder| folder.display().to_string()).collect::<Vec<_>>().join(" ; ")
        };
        for (state, more, wanted) in [
            ("done", "", "/home/ada/Documents"),
            ("failed", "", "/home/ada/Documents"),
            // Its person said no, was not asked yet or stopped it.
            ("refused", "", ""),
            ("doing", "", ""),
            ("stopped", "", ""),
            // A server that runs on, or ran until then.
            ("doing", r#","background":true"#, "/home/ada/Documents"),
            ("stopped", r#","background":true"#, "/home/ada/Documents"),
        ] {
            assert_eq!(folders(state, more, "cd ~/Documents && cat notes.md"), wanted, "{state} {more}");
        }
        assert_eq!(folders("done", "", "cd /net/studio/w && ls; git -C /Network/Servers/w log; cd /w/server"), "/w/server");
        // Nor is a file it names looked for, in the turn or before.
        let refused = || known(J::parse(r#"{"verb":"read","what":"/home/ada/Documents/notes.md","state":"refused"}"#).unwrap(), None);
        let worked = worked(vec![refused()], vec![refused()], None);
        assert_eq!([worked.touched("notes.md", true, |_| true), worked.touched("notes.md", false, |_| true)], [[""; 0]; 2].map(|none| none.map(PathBuf::from).to_vec()));
    }

    #[test]
    fn the_files_a_turn_touched_are_told_by_their_end_the_last_first() {
        let two = J::obj().with("verb", "edit").with("what", "src/a/mod.rs, src/b/mod.rs").with("diff", "--- a/src/a/mod.rs\n+++ b/src/a/mod.rs\n@@ -1 +1 @@\n--- a/src/b/mod.rs\n+++ b/src/b/mod.rs\n");
        let other = J::obj().with("folder", "/w/docs").with("named", J::Arr(vec![J::obj().with("path", "made.md")]));
        let turn = J::obj().with("kind", "turn").with("named", J::Arr(vec![J::obj().with("path", "src/made.rs")])).with("checkpoint", J::obj().with("others", J::Arr(vec![other])));
        let steps = vec![
            step("run", "cd ../server && sed -n 1,20p src/app.rs | head"),
            step("edit", "src/talk/feed.rs"),
            step("read", "/w/server/feed.rs"),
            step("read", "src/talk/feed.rs"),
            step("edit", "gone/feed.rs"),
            step("search", "feed.rs"),
            known(two, None),
            // What changed in the turn, whatever changed it.
            known(turn, None),
        ];
        let worked = worked(steps, vec![step("edit", "old/feed.rs")], None);
        let all = |said: &str, own: bool| worked.touched(said, own, |path| !path.ends_with("gone/feed.rs")).iter().map(|path| path.display().to_string()).collect::<Vec<_>>().join(" ; ");
        assert_eq!(all("feed.rs", true), "/w/orbit/src/talk/feed.rs ; /w/server/feed.rs");
        assert_eq!(all("talk/feed.rs", true), "/w/orbit/src/talk/feed.rs");
        assert_eq!(all("feed.rs", false), "/w/orbit/old/feed.rs");
        assert_eq!(all("mod.rs", true), "/w/orbit/src/a/mod.rs ; /w/orbit/src/b/mod.rs");
        assert_eq!(all("alk/feed.rs", true) + &all("eed.rs", true), "");
        assert_eq!((all("made.rs", true), all("made.md", true)), ("/w/orbit/src/made.rs".into(), "/w/docs/made.md".into()));
        // One of a command is where that went, else where it began.
        assert_eq!(all("app.rs", true), "/w/server/src/app.rs");
        let from = worked.touched("app.rs", true, |path| path.starts_with("/w/orbit"));
        assert_eq!(from, [Path::new("/w/orbit/src/app.rs")]);
    }

    #[test]
    fn a_command_names_a_path_whole_and_never_a_part_of_a_name() {
        for (command, wanted) in [
            ("cat src/app.rs", "src/app.rs"),
            ("sed -i '' s/a/b/ \"/w/x/app.rs\" app.rs", "/w/x/app.rs app.rs"),
            ("git diff HEAD:src/app.rs -- app.rs:12", "src/app.rs app.rs"),
            ("cat src/app.rs2 myapp.rs app.rs.bak app.rsx", ""),
            ("wc -l src/{app.rs,main.rs}", "app.rs"),
        ] {
            assert_eq!(mentions(command, "app.rs").join(" "), wanted, "{command}");
        }
    }
}

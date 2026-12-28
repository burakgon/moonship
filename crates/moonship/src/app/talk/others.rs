//! What an "@" names beside the files of its folder: the other
//! conversations, open and closed, and under them the projects, the agents
//! and the computers there are. Each is put in the words as what it is called
//! and how it is reached, so that any agent can do something with it.

use super::mentions::{self, Names};
use super::menu::{Row, Sign};
use super::pills::Talked;
use crate::app::icons::Icon;
use crate::letters;

/// The most conversations and projects of the list, and how many files stand
/// before them where nothing is typed yet.
const TALKS: usize = 5;
const PROJECTS: usize = 3;
const FILES_FIRST: usize = mentions::ROWS - TALKS;

/// Another conversation, as a message can name it.
#[derive(Debug, Clone, PartialEq)]
pub struct Other {
    pub talked: Talked,
    /// What its project is called, and when it was used last, in seconds
    /// since 1970.
    pub project: String,
    pub used: u64,
    pub open: bool,
}

/// All of it that is known for a field, for the computer its words go to.
#[derive(Debug, Default, PartialEq)]
pub struct Others {
    /// The conversations, the one used last first.
    pub talks: Vec<Other>,
    /// The other projects: what each is called, and its folder.
    pub projects: Vec<(String, String)>,
    /// The agents: how a command calls each, how a person does, and its mark.
    pub agents: Vec<(String, String, Icon)>,
    pub computers: Vec<String>,
    /// Some computer has yet to tell of its conversations.
    pub coming: bool,
}

/// What an "@" offers for what was `typed` after it: the files whose name has
/// that, then the conversations and the projects, then the files that only
/// have its letters, and the agents and computers where nothing else begins
/// so. Past a blank only what has all of it in its name: whatever has some of
/// its letters would be found for every sentence.
pub fn found(files: Result<&[String], Names>, typed: &str, lately: &[String], others: &Others, now: u64) -> Vec<Row> {
    // The files stand first: nothing before they are there.
    if files == Err(Names::Coming) {
        return Vec::new();
    }
    let typed = typed.strip_prefix('"').unwrap_or(typed);
    let long = typed.contains(char::is_whitespace);
    let mut files = mentions::ranked(files.unwrap_or_default(), typed, lately);
    if long {
        files.retain(|(rank, _)| *rank <= mentions::HAS);
    }
    let mut talks: Vec<(u8, &Other)> = others.talks.iter().filter_map(|other| Some((near(&other.talked.name, typed)?, other))).collect();
    // The ones used last stay first among those as near.
    talks.sort_by_key(|(rank, _)| *rank);
    talks.truncate(TALKS);
    let mut projects: Vec<(u8, &(String, String))> = if typed.is_empty() { Vec::new() } else { others.projects.iter().filter_map(|project| Some((near(&project.0, typed)?, project))).collect() };
    projects.sort_by_key(|(rank, _)| *rank);
    projects.truncate(PROJECTS);
    if typed.is_empty() && !(talks.is_empty() && !others.coming) {
        files.truncate(FILES_FIRST);
    }
    let begins = files.iter().map(|(rank, _)| *rank).chain(talks.iter().map(|(rank, _)| *rank)).chain(projects.iter().map(|(rank, _)| *rank)).any(|rank| rank <= mentions::BEGINS);
    let named = |words: &str| near(words, typed).is_some_and(|rank| rank <= mentions::BEGINS);
    let mut last = Vec::new();
    if !typed.is_empty() && !begins {
        let agents = others.agents.iter().filter(|(id, title, _)| named(id) || named(title));
        last.extend(agents.map(|(id, title, icon)| Row { sign: Sign::Mark(*icon), name: title.clone(), from: "Agent".into(), puts: format!("“{title}” (moonship ask {id}) "), ..Row::default() }));
        let computers = others.computers.iter().filter(|name| named(name));
        last.extend(computers.map(|name| Row { sign: Sign::Mark(Icon::Monitor), name: name.clone(), from: "Computer".into(), puts: format!("“{name}” (moonship --on {}) ", super::pills::one_word(name)), ..Row::default() }));
        last.truncate(PROJECTS);
    }
    let rest = mentions::ROWS.saturating_sub(talks.len() + projects.len() + last.len());
    files.truncate(rest);
    let loose = files.partition_point(|(rank, _)| *rank <= mentions::HAS);
    let loose: Vec<Row> = files.split_off(loose).into_iter().map(|(_, row)| row).collect();
    let mut rows: Vec<Row> = files.into_iter().map(|(_, row)| row).collect();
    rows.extend(talks.into_iter().map(|(_, other)| other.row(now)));
    rows.extend(projects.into_iter().map(|(_, (name, folder))| Row { sign: Sign::Folder, name: name.clone(), aside: folder.clone(), from: "Project".into(), puts: format!("{} ", mentions::at(folder)), ..Row::default() }));
    rows.extend(loose);
    rows.extend(last);
    rows
}

/// Whether anything there is can go on from the words that are `finished`:
/// past them the list stays open only for that.
pub fn goes_on(files: Result<&[String], Names>, finished: &str, others: &Others) -> bool {
    let finished = finished.strip_prefix('"').unwrap_or(finished);
    others.coming
        || files == Err(Names::Coming)
        || files.unwrap_or_default().iter().any(|path| letters::has(path, finished))
        || others.talks.iter().any(|other| letters::has(&other.talked.name, finished))
        || others.projects.iter().any(|(name, _)| letters::has(name, finished))
        || others.agents.iter().any(|(_, title, _)| letters::has(title, finished))
}

/// How near a name is to what was typed: as those of files are, but for the
/// letters in order, which every sentence has.
fn near(name: &str, typed: &str) -> Option<u8> {
    if letters::begins(name, typed) {
        return Some(if name.chars().count() == typed.chars().count() { mentions::WHOLE } else { mentions::BEGINS });
    }
    letters::has(name, typed).then_some(mentions::IN_NAME)
}

impl Other {
    fn row(&self, now: u64) -> Row {
        let on = self.talked.on.as_ref().map_or(String::new(), |on| format!(" · {on}"));
        let from = if self.open { "Open".to_owned() } else { crate::app::shipping::age(now, self.used) };
        Row { sign: Sign::Mark(Icon::agent(&self.talked.agent)), name: self.talked.name.clone(), aside: format!("{}{on}", self.project), from, puts: format!("{} ", self.talked.words()), ..Row::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn talk(name: &str, on: Option<&str>, used: u64, open: bool) -> Other {
        Other { talked: Talked { name: name.into(), on: on.map(str::to_owned), agent: "claude".into(), session: format!("5e55-{used}") }, project: "orbit".into(), used, open }
    }

    fn others() -> Others {
        Others {
            talks: vec![talk("Mend the parser", None, 9_000, true), talk("Parser of the notes", Some("workbench"), 5_000, false), talk("Tidy the feed", None, 100, false)],
            projects: vec![("hava-durumu".into(), "/w/hava-durumu".into()), ("parts".into(), "/w/my parts".into())],
            agents: vec![("claude@work".into(), "Claude Code · Work".into(), Icon::Claude)],
            computers: vec!["workbench".into()],
            coming: false,
        }
    }

    fn rows(files: &[&str], typed: &str, others: &Others) -> Vec<String> {
        let files = mentions::with_folders(files.iter().map(|path| (*path).to_owned()).collect());
        found(Ok(&files), typed, &[], others, 12_600).into_iter().map(|row| row.puts.trim_end().to_owned()).collect()
    }

    /// Files stand first, for they are what is meant most; then the
    /// conversations by their names, those of other computers with the word
    /// that reaches them, then projects. Agents and computers only where
    /// nothing else begins so.
    #[test]
    fn an_at_names_files_conversations_projects_agents_and_computers() {
        let files = ["src/parser.rs", "src/partial.md", "docs/pears.txt", "README.md"];
        let mend = "“Mend the parser” (moonship chat read claude:5e55-9000)";
        let notes = "“Parser of the notes” (moonship --on workbench chat read claude:5e55-5000)";
        // Letters in order alone come last.
        assert_eq!(rows(&files, "pars", &others()), ["@src/parser.rs", notes, mend, "@docs/pears.txt"]);
        assert_eq!(rows(&files, "part", &others()), ["@src/partial.md", "@\"/w/my parts\"", "@docs/pears.txt"]);
        assert_eq!(rows(&files, "hava", &others()), ["@/w/hava-durumu"]);
        assert_eq!(rows(&files, "tdy", &others()), [""; 0]);
        assert_eq!(rows(&["src/tidy_up.rs", "src/there_is_dynamite.rs"], "tidy", &others()), ["@src/tidy_up.rs", "“Tidy the feed” (moonship chat read claude:5e55-100)", "@src/there_is_dynamite.rs"]);
        assert_eq!(rows(&files, "workb", &others()), ["“workbench” (moonship --on workbench)"]);
        assert_eq!(rows(&files, "claude", &others()), ["“Claude Code · Work” (moonship ask claude@work)"]);
        assert_eq!(rows(&["claude.md"], "claude", &others()), ["@claude.md"]);
    }

    /// With nothing typed the files used lately leave room for the
    /// conversations used last; what each is and when it was used is said.
    #[test]
    fn with_nothing_typed_the_conversations_used_last_are_in_sight() {
        let many: Vec<String> = (0..40).map(|n| format!("src/part{n}.rs")).collect();
        let all = found(Ok(&many), "", &[], &others(), 12_600);
        assert_eq!((all.len(), all[6].sign, all[7].sign), (FILES_FIRST + 3, Sign::File, Sign::Mark(Icon::Claude)));
        assert_eq!([&all[7], &all[8]].map(|row| (row.name.as_str(), row.aside.as_str(), row.from.as_str())), [("Mend the parser", "orbit", "Open"), ("Parser of the notes", "orbit · workbench", "2h")]);
        // The same place is kept for them while they are still told.
        assert_eq!(found(Ok(&many), "", &[], &Others { coming: true, ..Others::default() }, 0).len(), FILES_FIRST);
        assert_eq!(found(Ok(&many), "", &[], &Others::default(), 0).len(), mentions::ROWS);
        assert_eq!([Names::Failed, Names::Coming].map(|names| found(Err(names), "", &[], &others(), 0).len()), [3, 0]);
    }

    /// Past a blank only what has all that was typed is offered, and it goes
    /// on as long as something has the words that are finished.
    #[test]
    fn past_a_blank_only_what_has_all_of_it_is_offered() {
        let files = ["src/parser.rs", "docs/My File.md", "src/mend_the_wind.rs"];
        assert_eq!(rows(&files, "mend the", &others()), ["“Mend the parser” (moonship chat read claude:5e55-9000)"]);
        assert_eq!(rows(&files, "\"my f", &others()), ["@\"docs/My File.md\""]);
        assert_eq!(rows(&files, "parser is", &others()), [""; 0]);
        let paths = files.map(str::to_owned);
        let on = |finished: &str| goes_on(Ok(&paths), finished, &others());
        assert_eq!(["mend ", "mend the ", "my ", "claude code ", "src ", "mend a ", "parser is "].map(on), [true, true, true, true, false, false, false]);
        assert!(goes_on(Err(Names::Coming), "mend a ", &others()) && !goes_on(Err(Names::Failed), "mend a ", &others()));
    }
}

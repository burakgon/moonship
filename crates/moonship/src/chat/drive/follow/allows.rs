//! What Claude Code asks leave for, as Moonship's mod hears it (0.52): the
//! whole of a command, of a change or of what another tool is given, where
//! its dialog shows what the screen has room for, with the step it is and the
//! sub-agent that asks. The card has all of that. Its answers are the
//! dialog's, each given there by its key as ever: the mod gives no leave and
//! refuses none. What it told is taken only where the screen shows the same;
//! else, and without it, the card says what stands on the screen.
use super::*;
use crate::chat::drive::claude::allow_card;
use crate::chat::drive::prompt::bare;
use std::path::Path;

/// How long the mod may take to say whose dialog came last.
const SAYS: Duration = Duration::from_millis(700);

pub(super) const ANOTHER: &str = "The Terminal asks something else now.";
const THERE: &str = "Answer it in the Terminal.";

#[derive(Debug, Default)]
pub(super) struct Allows {
    /// What the mod told last that leave is asked for.
    last: Option<Asked>,
    /// The card that was made of what it told, and of which call.
    card: Option<(String, String)>,
}

#[derive(Debug)]
struct Asked {
    /// The id of its call.
    id: String,
    tool: String,
    input: J,
    /// Why Claude Code asks, in its own words.
    reason: String,
    /// The plugin whose doing it is, and the sub-agent's name for itself.
    plugin: Option<String>,
    agent: Option<String>,
    /// Where a command of the conversation's own goes on.
    folder: Option<String>,
}

impl Asked {
    /// Whether `menu` is the dialog for it, under a Status that says `told`:
    /// it asks as for such a tool, and the one shows it or the other names it.
    fn stands(&self, menu: &Menu, told: &str) -> bool {
        let word = |names: &[&str]| names.iter().find_map(|name| self.input.str(name)).filter(|word| !word.is_empty());
        let (command, file) = (word(&["command"]), word(&["file_path", "notebook_path"]));
        let about = command.or(file).or_else(|| word(&["url", "query", "pattern", "path", "skill"])).map(bare);
        let changes = file.filter(|_| self.tool != "Read").and_then(|path| Path::new(path).file_name()?.to_str());
        let asks = match changes {
            Some(name) => bare(&menu.question).ends_with(&bare(&format!("{name}?"))),
            None if self.tool == "WebFetch" => menu.question.contains("fetch"),
            None => menu.question == "Do you want to proceed?",
        };
        // `approve Bash: ls`, and `approve orbit - find (MCP)`; of what is
        // long it says nothing.
        let named = told.strip_prefix("approve ").and_then(|said| match said.split_once(": ") {
            Some((_, words)) => Some(about.as_ref().is_some_and(|about| about.starts_with(&bare(words.trim_end_matches('…'))))),
            None => said.strip_suffix(" (MCP)").map(|said| self.tool.strip_prefix("mcp__").is_some_and(|tool| letters(tool) == letters(said))),
        });
        let shown = match (command, changes) {
            (Some(command), _) => menu.is_of(command),
            (None, Some(_)) => asks,
            (None, None) => named == Some(true) || about.as_ref().zip(menu.body.as_deref()).is_some_and(|(about, body)| bare(body).contains(about.as_str())),
        };
        asks && shown && named != Some(false)
    }

    /// Why it is asked, where that says more than the question does.
    fn why(&self) -> Option<&str> {
        const NOTHING: [&str; 3] = ["Claude requested permissions to ", "The following parts require approval", "The path is inside the working directories for this session"];
        let first = self.reason.split("\n\n").next().map(str::trim)?;
        (!first.is_empty() && !NOTHING.iter().any(|words| first.contains(words))).then_some(first)
    }
}

/// The letters and digits of a name, however its words are kept apart.
fn letters(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// The answers of a dialog as a card has them: plain yes and no, and those
/// that allow more, whole. A no that leads on to words is one, too: they are
/// said in the chat.
pub(super) fn choices(menu: &Menu) -> Vec<J> {
    let choice = |(number, words): &(u32, Option<String>)| {
        let choice = J::obj().with("id", number.to_string());
        match words.as_deref()? {
            "Yes" => Some(choice.with("name", "Allow").with("main", true)),
            words if words == "No" || words.starts_with("No, ") => Some(choice.with("name", "Don’t Allow").with("no", true)),
            words if words.starts_with("Yes, ") => Some(choice.with("name", words).with("standing", true)),
            _ => None,
        }
    };
    menu.answers.iter().filter_map(choice).collect()
}

/// Whose it is, in the first line of a card's `why`.
pub(super) fn for_a_sub_agent(does: &str) -> String {
    if does.is_empty() { "For a sub-agent".to_owned() } else { format!("For a sub-agent: {does}") }
}

impl Follow {
    /// The mod heard what leave is asked for, as its dialog comes.
    pub(super) fn is_to_allow(&mut self, said: &J) {
        let word = |name: &str| said.str(name).filter(|word| !word.is_empty()).map(str::to_owned);
        let Some((id, tool)) = word("asks").zip(word("tool")) else { return };
        // Told once more, as the mod is loaded anew; and what has a card of
        // another kind.
        if self.allows.last.as_ref().is_some_and(|last| last.id == id) || matches!(tool.as_str(), "AskUserQuestion" | "ExitPlanMode") {
            return;
        }
        let input = said.get("input").cloned().unwrap_or_default();
        self.allows.last = Some(Asked { id, tool, input, reason: word("reason").unwrap_or_default(), plugin: word("plugin"), agent: word("agent"), folder: word("folder") });
        // A card of what the screen alone shows gets the rest.
        let approval = self.asking.is_some() && matches!(self.told.kind.as_str(), "permission" | "") && self.shown.is_none() && !self.is_raced();
        if approval && self.card.as_ref().is_some_and(|card| card.str("of") == Some("allow") && self.made_of(card).is_none()) {
            self.looking = Some(Instant::now() + SHOWS);
        }
        // The Status tells of it by now.
        self.watch.again(Instant::now());
    }

    /// The call that `card` was made of, as the mod told it.
    fn made_of(&self, card: &J) -> Option<&str> {
        self.allows.card.as_ref().filter(|(made, _)| Some(made.as_str()) == card.str("id")).map(|(_, id)| id.as_str())
    }

    /// Whether a new report of the Status is of the ask that has the open card:
    /// the mod told of none since, and its dialog stands there.
    pub(super) fn is_told_already(&self) -> bool {
        let there = || self.screen().ok().as_ref().and_then(crate::chat::drive::prompt::menu);
        self.told.kind == "permission" && self.is_whole() && self.menu.as_ref().is_some_and(|before| there().is_some_and(|now| now.same(before)))
    }

    /// Whether the open card is of what the mod told of last.
    fn is_whole(&self) -> bool {
        let made = self.card.as_ref().and_then(|card| self.made_of(card));
        made.is_some() && made == self.allows.last.as_ref().map(|last| last.id.as_str())
    }

    /// Whether the open card is of another ask than the one that stands there
    /// as `menu` now, though they may look the same.
    pub(super) fn asks_another(&self, menu: &Menu) -> bool {
        let made = self.card.as_ref().and_then(|card| self.made_of(card)).filter(|_| !self.is_whole());
        made.is_some_and(|_| self.allows.last.as_ref().is_some_and(|last| last.stands(menu, &self.told.message)))
    }

    /// The open card with all that is known of what `menu` asks for: none
    /// where the mod told of no such ask.
    pub(super) fn allow_whole(&mut self, menu: &Menu) -> Option<J> {
        let asked = self.allows.last.as_ref().filter(|asked| asked.stands(menu, &self.told.message))?;
        let card = self.card.as_ref()?;
        let mut item = J::obj();
        for key in ["id", "kind", "state", "turn", "action"] {
            if let Some(value) = card.get(key) {
                item.set(key, value.clone());
            }
        }
        let mut item = allow_card(item, &asked.tool, &asked.input, None, None, &self.told.folder);
        match item.str("code").map(str::to_owned) {
            Some(code) if matches!(asked.tool.as_str(), "Edit" | "MultiEdit" | "Write") => item.set("diff", code),
            // A tool that is given nothing.
            Some(code) if code == "{}" => drop(item.remove("code")),
            _ => {}
        }
        item.set("step", asked.id.as_str());
        let mut why = Vec::new();
        if let Some(agent) = &asked.agent {
            let (step, does) = self.step_of(agent).unzip();
            if let Some(step) = step {
                item.set("in", step);
            }
            why.push(for_a_sub_agent(&does.unwrap_or_default()));
        }
        why.extend(asked.plugin.as_ref().map(|plugin| format!("From the plugin {plugin}")));
        why.extend(item.str("why").map(str::to_owned));
        why.extend(menu.beside.iter().cloned());
        if menu.beside.is_empty() {
            why.extend(asked.why().map(str::to_owned));
        }
        if !why.is_empty() {
            item.set("why", why.join("\n"));
        }
        if let Some(folder) = asked.folder.as_deref().filter(|folder| asked.input.str("command").is_some() && *folder != self.told.folder) {
            item.set("where", folder);
        }
        // Without all of its answers in sight it is answered there.
        let choices = choices(menu);
        let whole = menu.all && choices.iter().any(|choice| choice.flag("main"));
        item.set("choices", J::Arr(if whole { choices } else { Vec::new() }));
        self.allows.card = Some((item.str("id").unwrap_or_default().to_owned(), asked.id.clone()));
        Some(item)
    }

    /// Whether the dialog of the card `ask`, which looks as `menu` did, is
    /// still that one, by the mod's word where it is there. One that the
    /// screen shows in part is answered by that word alone.
    pub(super) fn is_last(&mut self, ask: &J, menu: &Menu) -> Result<(), String> {
        let whole = menu.body.is_some();
        let Some(id) = self.made_of(ask).map(str::to_owned).filter(|_| self.line.can("asks")) else {
            return if whole { Ok(()) } else { Err(THERE.into()) };
        };
        let asked = self.line.ask(J::obj().with("do", "asks"), SAYS);
        let last = asked.and_then(|asked| self.line.answer_to(asked, SAYS + STEP));
        // What else came meanwhile.
        self.mod_said(Instant::now());
        match last {
            Some(Ok(J::Str(last))) if last == id => Ok(()),
            Some(Ok(J::Str(_))) => Err(ANOTHER.into()),
            _ if whole => Ok(()),
            _ => Err(THERE.into()),
        }
    }

    /// Whether leave was asked for something else since the card `ask`: that
    /// one has its answer.
    pub(super) fn is_past(&mut self, ask: &J) -> bool {
        self.mod_said(Instant::now());
        self.made_of(ask).is_some_and(|id| self.allows.last.as_ref().is_some_and(|last| last.id != id))
    }

    /// The mod is gone, or the conversation: of what comes to stand there
    /// nobody told.
    pub(super) fn none_to_allow(&mut self) {
        self.allows = Allows::default();
    }
}

#[cfg(test)]
mod tests {
    use super::super::chosen::tests::follow;
    use super::*;
    use crate::chat::drive::prompt::menu;

    /// A dialog `cols` wide and at most `rows` high, as Claude Code draws it:
    /// one that is higher is cut at its top and counts what is out of sight.
    fn dialog(cols: usize, rows: usize, over: &[&str], question: &str, answers: &[&str]) -> Menu {
        let long = |line: &str| if matches!(line, "─" | "╌") { line.repeat(cols) } else { line.to_owned() };
        let mut all: Vec<String> = ["─"].iter().chain(over).map(|line| long(line)).collect();
        all.extend([String::new(), format!(" {question}")]);
        all.extend(answers.iter().enumerate().map(|(k, words)| format!(" {} {}. {words}", if k == 0 { '❯' } else { ' ' }, k + 1)));
        let keys = " tab to amend · esc to cancel";
        let cut = (all.len() + 2).saturating_sub(rows);
        if cut > 0 {
            all.drain(..cut);
            all.extend([format!(" ↑ {cut} more lines"), keys.to_owned()]);
        } else {
            all.extend([String::new(), keys.to_owned()]);
        }
        let mut screen = vt::Screen::new(cols as u16, rows as u16);
        for (k, line) in all.iter().enumerate() {
            screen.feed(format!("\x1b[{};1H{line}", k + 1).as_bytes());
        }
        menu(&screen).unwrap()
    }

    const PROCEED: &str = "Do you want to proceed?";
    const ANSWERS: [&str; 3] = ["Yes", "Yes, and don't ask again for: touch *", "No"];

    fn bash(command: &str) -> Menu {
        dialog(80, 24, &[" Bash command", " Make a file", "", "╌", &format!(" {command}"), "╌"], PROCEED, &ANSWERS)
    }

    /// A reader with the open card of a dialog, of which the mod says `said`.
    fn asked(said: &str, message: &str) -> Follow {
        let mut reader = follow();
        (reader.told.kind, reader.told.message, reader.told.folder) = ("permission".into(), message.into(), "/w/orbit".into());
        reader.asking = Some(1);
        reader.card = Some(J::parse(r#"{"id":"ask-1-1","kind":"ask","state":"open","of":"allow","title":"Claude Code asks something in the Terminal.","turn":"t1","action":{"id":"terminal"},"choices":[]}"#).unwrap());
        reader.is_to_allow(&J::parse(said).unwrap());
        reader
    }

    #[test]
    fn a_card_has_all_that_leave_is_asked_for_and_the_answers_of_the_dialog() {
        let mut reader = asked(r#"{"asks":"toolu_1","tool":"Bash","input":{"command":"touch a.txt","description":"Make a file"},"reason":"touch needs approval.","folder":"/w/orbit/src"}"#, "approve Bash: touch a.txt");
        assert!(reader.looking.is_some(), "the card gets the rest");
        let card = reader.allow_whole(&bash("touch a.txt")).unwrap();
        let of = |name: &str| card.str(name).unwrap_or_default().to_owned();
        assert_eq!([of("id"), of("turn"), of("title"), of("code"), of("step"), of("where")], ["ask-1-1", "t1", "Run this command?", "touch a.txt", "toolu_1", "/w/orbit/src"]);
        assert_eq!(of("why"), "Make a file\ntouch needs approval.");
        assert!(card.get("what").is_none() && card.get("drawn").is_none() && card.get("action").is_some());
        let choices: Vec<String> = card.arr("choices").iter().map(|choice| format!("{} {} {}", choice.str("id").unwrap(), choice.str("name").unwrap(), ["main", "standing", "no"].iter().find(|kind| choice.flag(kind)).unwrap())).collect();
        assert_eq!(choices, ["1 Allow main", "2 Yes, and don't ask again for: touch * standing", "3 Don’t Allow no"]);
        // The dialog's own reason goes before the one Claude Code gives the
        // mod, without what is said of its keys.
        let warned = [" Bash command", " Make a file", "", "╌", " touch a.txt", "╌", "", " A rule of this project asks about it.", " /permissions to update rules"];
        let card = reader.allow_whole(&dialog(80, 24, &warned, PROCEED, &ANSWERS)).unwrap();
        assert_eq!(card.str("why"), Some("Make a file\nA rule of this project asks about it."));
        // One with nothing to say but that it asks.
        for reason in ["Claude requested permissions to use Bash, but you haven't granted it yet.", "touch in '/w/orbit/a.txt' needs approval. The path is inside the working directories for this session, but", ""] {
            let said = J::obj().with("asks", format!("of {reason}")).with("tool", "Bash").with("input", J::obj().with("command", "touch a.txt")).with("reason", reason).with("folder", "/w/orbit");
            reader.is_to_allow(&said);
            let card = reader.allow_whole(&bash("touch a.txt")).unwrap();
            assert_eq!((card.str("why"), card.str("where")), (None, None), "{reason}");
        }
    }

    #[test]
    fn a_change_a_tool_of_a_server_and_what_a_plugin_asks_for_stand_there_as_they_are() {
        let folder = std::env::temp_dir().join(format!("ms-allows-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("a.txt"), "one\ntwo\n").unwrap();
        let path = folder.join("a.txt").display().to_string();
        let said = J::obj().with("asks", "toolu_1").with("tool", "Edit").with("input", J::obj().with("file_path", path.as_str()).with("old_string", "two").with("new_string", "2")).with("plugin", "tidy");
        let mut reader = asked(&said.text(), &format!("approve Update: {path}"));
        // The screen has room for none of it.
        let menu = dialog(80, 8, &[" Edit file", " a.txt", "", "╌", " 1  one", " 2 -two", " 2 +2", "╌"], "Do you want to make this edit to a.txt?", &ANSWERS);
        assert!(menu.body.is_none());
        let card = reader.allow_whole(&menu).unwrap();
        assert_eq!((card.str("title"), card.str("why")), (Some("Make this edit?"), Some("From the plugin tidy")));
        assert!(card.str("diff").unwrap().contains("-two\n+2\n") && card.str("diff") == card.str("code"));
        assert_eq!(card.arr("choices").len(), 3, "its answers are in sight");
        std::fs::remove_dir_all(folder).unwrap();
        // What a tool of a server is given, and nothing where it is that.
        let server = |input: &str| {
            let mut reader = asked(&format!(r#"{{"asks":"toolu_1","tool":"mcp__orbit__find_all","input":{input}}}"#), "approve orbit - find_all (MCP)");
            reader.allow_whole(&dialog(80, 24, &[" Tool use", "", " orbit — Find All Tool: (MCP)", "", " About the orbit — Find All Tool:", " │ Finds what is lost."], PROCEED, &ANSWERS)).unwrap()
        };
        let card = server(r#"{"where":"here"}"#);
        assert_eq!((card.str("code"), card.str("why")), (Some("{\n  \"where\": \"here\"\n}"), Some("Finds what is lost.")));
        assert!(server("{}").get("code").is_none());
    }

    #[test]
    fn a_sub_agents_says_whose_it_is_and_answers_out_of_sight_are_given_there() {
        let folder = std::env::temp_dir().join(format!("ms-allows-of-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("one/subagents")).unwrap();
        std::fs::write(folder.join("one/subagents/agent-a1.meta.json"), r#"{"agentType":"tester","description":"Look at the tests","toolUseId":"toolu_7"}"#).unwrap();
        let mut reader = asked(r#"{"asks":"toolu_1","tool":"Bash","input":{"command":"touch a.txt","description":"Make a file"},"agent":"a1"}"#, "approve Bash: touch a.txt");
        reader.path = Some(folder.join("one.jsonl"));
        let mut menu = bash("touch a.txt");
        let card = reader.allow_whole(&menu).unwrap();
        assert_eq!((card.str("in"), card.str("why"), card.get("where")), (Some("toolu_7"), Some("For a sub-agent: Look at the tests\nMake a file"), None));
        assert_eq!(card.arr("choices").len(), 3);
        menu.all = false;
        assert!(reader.allow_whole(&menu).unwrap().arr("choices").is_empty());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn only_the_dialog_that_shows_it_or_whose_status_names_it_is_taken_for_the_one_the_mod_told_of() {
        let stands = |said: &str, message: &str, menu: &Menu| asked(said, message).allow_whole(menu).is_some();
        let command = |command: &str| J::obj().with("asks", "toolu_1").with("tool", "Bash").with("input", J::obj().with("command", command)).text();
        assert!(stands(&command("touch a.txt"), "approve Bash: touch a.txt", &bash("touch a.txt")));
        assert!(stands(&command("touch a.txt"), "permission prompt", &bash("touch a.txt")));
        // Another command stands there, or the Status names another.
        assert!(!stands(&command("touch a.txt"), "permission prompt", &bash("touch b.txt")));
        assert!(!stands(&command("touch a.txt"), "approve Bash: touch b.txt", &bash("touch a.txt")));
        // Of one that is cut at its top the end is there.
        let rows: Vec<String> = (1..=30).map(|k| format!(" │ echo {k}")).collect();
        let long = (1..=30).map(|k| format!("echo {k}")).collect::<Vec<_>>().join("\n");
        let over: Vec<&str> = [" Bash command", "", "╌"].into_iter().chain(rows.iter().map(String::as_str)).chain(["╌"]).collect();
        let cut = dialog(80, 16, &over, PROCEED, &ANSWERS);
        assert!(cut.body.is_none() && !cut.first && !cut.shows.is_empty());
        assert!(stands(&command(&long), "permission prompt", &cut));
        assert!(!stands(&command(&format!("{long}\nrm -r .")), "permission prompt", &cut));
        // Of a tool of which neither says what it is given nobody can be sure.
        let fetch = r#"{"asks":"toolu_1","tool":"WebFetch","input":{"url":"https://example.com/a","prompt":"What is it?"}}"#;
        let page = |url: &str| dialog(80, 24, &[" Fetch", "", "╌", &format!(" {url}"), "╌"], "Do you want to allow Claude to fetch this content?", &["Yes", "No, and tell Claude what to do differently"]);
        assert!(stands(fetch, "approve Fetch: https://example.com/a", &page("https://example.com/a")));
        assert!(stands(fetch, "permission prompt", &page("https://example.com/a")));
        assert!(!stands(fetch, "permission prompt", &page("https://example.com/b")));
        assert!(!stands(r#"{"asks":"toolu_1","tool":"Orbit","input":{}}"#, "permission prompt", &bash("touch a.txt")));
        assert_eq!(choices(&page("https://example.com/a")).iter().map(|choice| choice.flag("no")).collect::<Vec<_>>(), [false, true]);
    }

    /// Two dialogs that look the same on the screen are two asks: the mod
    /// tells the one from the other.
    #[test]
    fn the_next_ask_that_looks_the_same_is_another() {
        let mut reader = asked(r#"{"asks":"toolu_1","tool":"Bash","input":{"command":"touch a.txt"}}"#, "approve Bash: touch a.txt");
        let menu = bash("touch a.txt");
        let card = reader.allow_whole(&menu).unwrap();
        reader.card = Some(card.clone());
        assert!(!reader.asks_another(&menu) && !reader.is_past(&card));
        reader.looking = None;
        reader.is_to_allow(&J::parse(r#"{"asks":"toolu_1","tool":"Bash","input":{"command":"touch a.txt"}}"#).unwrap());
        assert!(!reader.asks_another(&menu) && reader.looking.is_none(), "told once more");
        reader.is_to_allow(&J::parse(r#"{"asks":"toolu_2","tool":"Bash","input":{"command":"touch a.txt"}}"#).unwrap());
        assert!(reader.asks_another(&menu) && reader.is_past(&card));
        assert!(!reader.asks_another(&bash("touch b.txt")), "the one before stands there still");
        // Without the mod the screen is what there is.
        assert_eq!(reader.is_last(&card, &menu), Ok(()));
        let mut cut = menu.clone();
        cut.body = None;
        assert_eq!(reader.is_last(&card, &cut), Err(THERE.to_owned()));
        reader.none_to_allow();
        assert!(!reader.asks_another(&cut));
    }
}

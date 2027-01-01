//! Whose conversations a computer looked through, as its answers tell
//! (`agents` of `projects conversations`), and what Search says of that:
//! what was searched where nothing was found, and what was not, with why.
use crate::chat::js::J;

/// The agents of an answer, as they are called.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Looked {
    /// Whose conversations are read there.
    pub whole: Vec<String>,
    /// Of whom only the chats that were had there are.
    pub chats: Vec<String>,
    /// Whose cannot be without a program that is not there: with which.
    pub needs: Vec<(String, String)>,
    /// Of whom something is there and could not be read: of none, it is some
    /// of the chats that were had there.
    pub unread: Vec<Option<String>>,
}

impl Looked {
    /// As an answer tells it: none of a computer whose Moonship does not
    /// yet, and reads neither what was said to Pi nor to OpenCode.
    pub fn read(answer: &J) -> Option<Looked> {
        let J::Arr(agents) = answer.get("agents")? else { return None };
        let mut looked = Looked::default();
        let text = |agent: &J, key: &str| agent.str(key).filter(|text| !text.is_empty() && text.len() <= 64 && !text.chars().any(char::is_control)).map(str::to_owned);
        looked.unread.extend(answer.arr("unread").iter().map(|one| text(one, "title")));
        for agent in agents {
            let Some(title) = text(agent, "title") else { continue };
            match text(agent, "needs") {
                Some(program) => looked.needs.push((title, program)),
                None if agent.flag("chats") => looked.chats.push(title),
                None => looked.whole.push(title),
            }
        }
        Some(looked)
    }

    /// What the computer `on` lacks to read them all, and what it could not
    /// read, a sentence for each agent.
    pub fn lacks(&self, on: &str) -> Vec<String> {
        let on = called(on);
        let unread = self.unread.iter().map(|agent| match agent {
            Some(agent) => format!("Some of {agent}’s conversations could not be read on {on}."),
            None => format!("Some of the chats you had on {on} could not be read."),
        });
        self.needs.iter().map(|(agent, program)| format!("{agent}’s conversations need {program} on {on}.")).chain(unread).collect()
    }
}

/// An answer to a search: the name of the computer it came from, what that
/// looked through and, where it ended before the last of its conversations,
/// how many it read of how many.
pub type Answer<'a> = (&'a str, Option<&'a Looked>, Option<(usize, usize)>);

/// What is said where none of these answers had anything, a sentence each:
/// whose conversations were searched, whose were as chats had here alone,
/// and what else was not.
pub fn searched(answers: &[Answer]) -> Vec<String> {
    let known: Vec<&Looked> = answers.iter().filter_map(|(_, looked, _)| *looked).collect();
    // One that did not read them all may not have come to an agent's.
    let whole: Vec<&Looked> = answers.iter().filter(|(.., short)| short.is_none()).filter_map(|(_, looked, _)| *looked).collect();
    let mut lines = Vec::new();
    if let Some((first, others)) = whole.split_first() {
        // One that a computer could not read and does not say so of is not
        // said to be searched.
        let says = |other: &Looked, agent: &String| other.needs.iter().any(|(of, _)| of == agent) || other.unread.iter().flatten().any(|of| of == agent);
        let everywhere = |agent: &&String| others.iter().all(|other| other.whole.contains(agent) || says(other, agent));
        let names: Vec<&str> = first.whole.iter().filter(everywhere).map(String::as_str).collect();
        if !names.is_empty() {
            lines.push(format!("Searched: {}, and the chats you had here in the last 30 days.", names.join(", ")));
        }
    }
    lines.extend(ended(answers));
    let mut chats: Vec<String> = Vec::new();
    for agent in known.iter().flat_map(|looked| &looked.chats) {
        if !chats.contains(agent) {
            chats.push(agent.clone());
        }
    }
    if !chats.is_empty() {
        lines.push(format!("What was said to {} in a Terminal is not searched.", crate::versions::and(&chats)));
    }
    lines.extend(lacking(answers));
    lines
}

/// What these answers do not have, a sentence each: what their computers did
/// not come to, and what they lack something for.
pub fn left_out(answers: &[Answer]) -> Vec<String> {
    ended(answers).chain(lacking(answers)).collect()
}

/// How far each computer came that did not read all its conversations.
fn ended(answers: &[Answer]) -> impl Iterator<Item = String> {
    answers.iter().filter_map(|(on, _, short)| short.map(|(read, of)| format!("Searched {read} of {of} conversations on {}.", called(on))))
}

fn lacking(answers: &[Answer]) -> impl Iterator<Item = String> {
    answers.iter().flat_map(|(on, looked, _)| looked.map_or_else(|| vec![older(on)], |looked| looked.lacks(on)))
}

/// What a computer is called in a sentence.
pub fn called(on: &str) -> &str {
    if on == "local" { "this computer" } else { on }
}

/// What is said of a computer whose Moonship reads fewer agents' words.
fn older(on: &str) -> String {
    match on {
        "local" => "Update Moonship on this computer to search Pi and OpenCode too.".into(),
        name => format!("Update Moonship on {name} to search Pi and OpenCode there too."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: &str = r#"{"name":"claude","title":"Claude Code"},{"name":"codex","title":"Codex"},{"name":"pi","title":"Pi"},{"name":"opencode","title":"OpenCode"},{"name":"antigravity","title":"Antigravity"}"#;

    fn looked(agents: &str) -> Looked {
        Looked::read(&J::parse(&format!(r#"{{"version":1,"agents":[{agents}]}}"#)).unwrap()).unwrap()
    }

    #[test]
    fn what_was_searched_is_said_as_its_computer_tells_it() {
        let all = looked(ALL);
        let whole = "Searched: Claude Code, Codex, Pi, OpenCode, Antigravity, and the chats you had here in the last 30 days.";
        assert_eq!(searched(&[("local", Some(&all), None)]), [whole]);
        // Those of whom only the chats had here are.
        let chats = |titles: &[&str]| looked(&format!("{ALL}{}", titles.iter().map(|title| format!(r#",{{"name":"x","title":"{title}","chats":true}}"#)).collect::<String>()));
        let terminals = |titles: &[&str]| searched(&[("local", Some(&chats(titles)), None)]).pop().unwrap();
        assert_eq!(searched(&[("local", Some(&chats(&["Gemini CLI"])), None)]), [whole, "What was said to Gemini CLI in a Terminal is not searched."]);
        assert_eq!(terminals(&["Gemini CLI", "Qwen Code"]), "What was said to Gemini CLI and Qwen Code in a Terminal is not searched.");
        assert_eq!(terminals(&["Gemini CLI", "Kimi Code", "Droid"]), "What was said to Gemini CLI, Kimi Code and Droid in a Terminal is not searched.");
        // What cannot be read for want of a program is not said to be
        // searched, and says what it needs.
        let lacks = looked(&ALL.replace(r#""title":"OpenCode""#, r#""title":"OpenCode","needs":"sqlite3""#));
        let needs = "OpenCode’s conversations need sqlite3 on this computer.";
        assert_eq!(searched(&[("local", Some(&lacks), None)]), ["Searched: Claude Code, Codex, Pi, Antigravity, and the chats you had here in the last 30 days.", needs]);
        assert_eq!(left_out(&[("local", Some(&lacks), None)]), [needs]);
        assert!(left_out(&[("local", Some(&all), None)]).is_empty());
        // A name that would break the line is none.
        assert_eq!(looked(r#"{"title":"Bad\u001b[2J"},{"title":""},{"name":"pi"}"#), Looked::default());
    }

    #[test]
    fn of_several_computers_each_says_what_it_did_not_look_through() {
        let (all, lacks) = (looked(ALL), looked(&ALL.replace(r#""title":"OpenCode""#, r#""title":"OpenCode","needs":"sqlite3""#)));
        let whole = "Searched: Claude Code, Codex, Pi, OpenCode, Antigravity, and the chats you had here in the last 30 days.";
        assert_eq!(searched(&[("local", Some(&all), None), ("studio", Some(&lacks), None)]), [whole, "OpenCode’s conversations need sqlite3 on studio."]);
        // One of a Moonship before this tells nothing of it.
        assert_eq!(Looked::read(&J::parse(r#"{"version":1,"conversations":[]}"#).unwrap()), None);
        let update = "Update Moonship on studio to search Pi and OpenCode there too.";
        assert_eq!(searched(&[("local", Some(&all), None), ("studio", None, None)]), [whole, update]);
        assert_eq!(searched(&[("studio", None, None)]), [update]);
        // What was there and could not be read is said, of each and of the chats.
        let some = J::parse(&format!(r#"{{"version":1,"unread":[{{"chats":true}},{{"name":"claude","title":"Claude Code"}}],"agents":[{}]}}"#, ALL.replace(r#"{"name":"claude","title":"Claude Code"},"#, ""))).unwrap();
        let some = Looked::read(&some).unwrap();
        let could_not = ["Some of the chats you had on studio could not be read.", "Some of Claude Code’s conversations could not be read on studio."];
        assert_eq!(searched(&[("local", Some(&all), None), ("studio", Some(&some), None)]), [whole, could_not[0], could_not[1]]);
        assert_eq!(left_out(&[("studio", Some(&some), None)]), could_not);
        // A database that could not be read there, and nobody knows why.
        let unread = looked(&ALL.replace(r#"{"name":"opencode","title":"OpenCode"},"#, ""));
        assert_eq!(searched(&[("local", Some(&all), None), ("studio", Some(&unread), None)]), ["Searched: Claude Code, Codex, Pi, Antigravity, and the chats you had here in the last 30 days."]);
    }

    /// Nobody knows whose conversations a computer had read when it ended
    /// before the last of them: none of its agents is said to be searched.
    #[test]
    fn of_one_that_did_not_read_them_all_it_is_said_how_far_it_came() {
        let all = looked(&format!(r#"{ALL},{{"name":"gemini","title":"Gemini CLI","chats":true}}"#));
        let here = "Searched 0 of 90 conversations on this computer.";
        let chats = "What was said to Gemini CLI in a Terminal is not searched.";
        assert_eq!(searched(&[("local", Some(&all), Some((0, 90)))]), [here, chats]);
        assert_eq!(left_out(&[("local", Some(&all), Some((0, 90)))]), [here]);
        // The others are told as they are, one of before this too.
        let studio = "Searched 40 of 90 conversations on studio.";
        let whole = "Searched: Claude Code, Codex, Pi, OpenCode, Antigravity, and the chats you had here in the last 30 days.";
        assert_eq!(searched(&[("local", Some(&all), None), ("studio", Some(&all), Some((40, 90)))]), [whole, studio, chats]);
        assert_eq!(searched(&[("studio", None, Some((40, 90)))]), [studio, "Update Moonship on studio to search Pi and OpenCode there too."]);
    }
}

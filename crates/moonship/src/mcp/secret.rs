//! A key or a password for the agent in a Terminal, as `moonship secret ask`
//! gets it: the person gives it on a card in the agent's own chat, and the
//! agent is told the path of a file.
use super::{
    schema::{Args, Field, Tool, Type::*},
    tools::Output,
};
use crate::chat::js::J;
use crate::chat::secrets::ask::{self, Came, Wish};
use std::time::Duration;

/// How long a call waits for the person: many clients end one after a
/// minute, and hear nothing of what became of it.
const WAITS: Duration = Duration::from_secs(50);

pub const TOOL: Tool = Tool {
    name: "secret",
    purpose: "Ask the user for a key, a password or a token on a card in this chat. Never ask for one in words. Returns the path of a file to read inside commands, never the value. Where nobody has answered after 50 seconds, call it again with the same values to go on waiting.",
    fields: &[
        Field::new("ask", Text, "What the user is to give, as: npm token. Several, one a line. Begin a line with a variable's name to choose it, as: NPM_TOKEN: npm token."),
        Field::new("why", Text, "What it is for, in a few words, as: to publish orbit."),
        Field::new("url", Text, "The page where the user finds or makes it.").optional(),
        Field::new("optional", Boolean, "True where you can go on without any one of them.").optional(),
    ],
    read_only: false,
};

pub fn run(terminal: u32, a: &Args<'_>) -> Result<Output, String> {
    let wish = Wish { fields: fields(a.text("ask"), a.flag("optional", false)), why: a.text("why").trim().to_owned(), url: a.text("url").trim().to_owned(), stands: None };
    let came = ask::asks(terminal, &wish, Some(WAITS))?;
    let told = came.json();
    Ok(Output::Object(match &came {
        Came::Waits => told.with("message", "Nobody has answered yet. Call it again with the same values to go on waiting."),
        came => told.with("message", came.advice()),
    }.text()))
}

/// The lines of `ask`, each with the name before its colon where that is one
/// a shell takes.
fn fields(ask: &str, optional: bool) -> Vec<J> {
    let field = |line: &str| {
        let named = line.split_once(':').filter(|(name, words)| crate::chat::secrets::valid_name(name.trim()) && !words.trim().is_empty());
        let field = match named {
            Some((name, words)) => J::obj().with("id", name.trim()).with("name", words.trim()),
            None => J::obj().with("name", line),
        };
        if optional { field.with("needed", false) } else { field }
    };
    ask.lines().map(str::trim).filter(|line| !line.is_empty()).map(field).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_names_a_key_and_may_say_its_variable() {
        let told = |ask: &str, optional| J::Arr(fields(ask, optional)).text();
        assert_eq!(told("npm token", false), r#"[{"name":"npm token"}]"#);
        assert_eq!(told(" NPM_TOKEN: npm token \n\nApp Store: key id\n", false), r#"[{"id":"NPM_TOKEN","name":"npm token"},{"name":"App Store: key id"}]"#);
        assert_eq!(told("NPM_TOKEN:", true), r#"[{"name":"NPM_TOKEN:","needed":false}]"#);
    }
}

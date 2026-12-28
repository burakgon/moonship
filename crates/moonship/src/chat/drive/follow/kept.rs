//! What a reader of the conversation that comes later has to hear of what
//! Moonship's mod said before ([`super::line`]): the program that holds the
//! line keeps no more than that.
use crate::chat::js::J;

/// The most kept of an answer that is written for a reader that comes in the
/// middle of it: a longer one is read from the transcript.
const MOST: usize = 256 << 10;

/// Its lines as the mod said them, the last of each kind.
#[derive(Default)]
pub(super) struct Kept {
    /// What the mod can do, the mode since it said that, how full the context
    /// is, and what to say next.
    can: Vec<u8>,
    mode: Vec<u8>,
    /// How its MCP servers stand since.
    servers: Vec<u8>,
    context: Vec<u8>,
    proposes: Vec<u8>,
    /// The message typed last, until the model is asked: the transcript has
    /// it by then.
    typed: Vec<u8>,
    /// The answer that is written now, by its request; and whether more of it
    /// was written than is kept: what is left of it says nothing.
    at: String,
    flow: Vec<u8>,
    long: bool,
    /// What the person is asked and has not answered, by the id of each.
    asked: Vec<(String, Vec<u8>)>,
    /// What leave was asked for last: a reader sees on the screen whether that
    /// stands there still.
    asks: Vec<u8>,
}

impl Kept {
    /// The mod said `line`.
    pub(super) fn takes(&mut self, line: &[u8]) {
        let said = std::str::from_utf8(line).ok().and_then(J::parse_agent).unwrap_or_default();
        let is = |words: &[&str]| words.iter().any(|word| said.get(word).is_some());
        if is(&["can"]) {
            (self.can, self.mode, self.servers) = (line.to_vec(), Vec::new(), Vec::new());
        } else if is(&["mode"]) {
            self.mode = line.to_vec();
        } else if is(&["servers"]) {
            self.servers = line.to_vec();
        } else if is(&["context"]) {
            self.context = line.to_vec();
        } else if is(&["proposes"]) {
            self.proposes = line.to_vec();
        } else if is(&["typed", "typed-with", "untyped"]) {
            self.begins("");
            self.typed = if is(&["untyped"]) { Vec::new() } else { line.to_vec() };
        } else if let Some(id) = said.str("question").or_else(|| said.str("over")) {
            self.asked.retain(|(asked, _)| asked != id);
            if is(&["question"]) {
                self.asked.push((id.to_owned(), line.to_vec()));
            }
        } else if is(&["asks"]) {
            self.asks = line.to_vec();
        } else if let Some(at) = said.str("begins").or_else(|| said.str("flow")) {
            if self.at != at {
                self.begins(at);
            }
            self.long |= self.flow.len() + line.len() > MOST;
            if self.long {
                self.flow = Vec::new();
            } else {
                self.flow.extend_from_slice(line);
            }
        }
    }

    /// Something else is written from here on, as the answer to request `at`.
    fn begins(&mut self, at: &str) {
        (self.at, self.flow, self.long) = (at.to_owned(), Vec::new(), false);
        (self.typed, self.proposes) = (Vec::new(), Vec::new());
    }

    /// All of it, in the order it is to be heard in.
    pub(super) fn all(&self) -> Vec<u8> {
        let asked = self.asked.iter().map(|(_, line)| &line[..]);
        [&self.can[..], &self.mode[..], &self.servers[..], &self.context[..], &self.proposes[..], &self.typed[..], &self.flow[..], &self.asks[..]].into_iter().chain(asked).collect::<Vec<_>>().concat()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_later_reader_hears_what_holds_and_nothing_that_is_over() {
        let mut kept = Kept::default();
        let mut says = |lines: &[&str]| {
            lines.iter().for_each(|line| kept.takes(format!("{line}\n").as_bytes()));
            String::from_utf8(kept.all()).unwrap().lines().map(str::to_owned).collect::<Vec<_>>()
        };
        const HERE: [&str; 2] = [r#"{"can":["show"],"model":"claude-opus-5-6"}"#, r#"{"context":{"tokens":2}}"#];
        fn with<'a>(more: &[&'a str]) -> Vec<&'a str> {
            [&HERE[..], more].concat()
        }
        assert_eq!(says(&[r#"{"can":[]}"#, HERE[0], r#"{"context":{"tokens":1}}"#, HERE[1], r#"{"proposes":"the tests"}"#]), with(&[r#"{"proposes":"the tests"}"#]));
        // The message stands until the model is asked, and nothing is
        // proposed over it.
        const TYPED: &str = r#"{"typed":"Go on","at":1}"#;
        const PICTURE: &str = r#"{"typed-with":[{"name":"a.png"}],"words":"Look","at":2}"#;
        assert_eq!(says(&[TYPED]), with(&[TYPED]));
        assert_eq!(says(&[PICTURE]), with(&[PICTURE]));
        assert_eq!(says(&[r#"{"untyped":"Look"}"#]), HERE);
        const ANSWER: [&str; 3] = [r#"{"begins":"t.0","began":3}"#, r#"{"flow":"t.0","pieces":[[0,"One"]]}"#, r#"{"flow":"t.0","pieces":[[0," two"],[]]}"#];
        assert_eq!(says(&[TYPED, ANSWER[0], ANSWER[1], ANSWER[2], "no line of it"]), with(&ANSWER));
        // The next answer alone, one of a mod that says nothing before it, and
        // none that is too long.
        const NEXT: &str = r#"{"flow":"t.1","pieces":[[0,"Three"]]}"#;
        assert_eq!(says(&[NEXT]), with(&[NEXT]));
        let long = format!(r#"{{"flow":"t.1","pieces":[[0,"{}"]]}}"#, "x".repeat(MOST));
        assert_eq!(says(&[&long, NEXT]), HERE);
        assert_eq!(says(&[ANSWER[0]]), with(&ANSWER[..1]));
        // What is asked stands until it is over, whatever else goes on.
        const ASKED: [&str; 2] = [r#"{"question":"toolu_1","questions":[]}"#, r#"{"question":"toolu_2","questions":[],"agent":"a1"}"#];
        assert_eq!(says(&ASKED), with(&[ANSWER[0], ASKED[0], ASKED[1]]));
        assert_eq!(says(&[r#"{"over":"toolu_1","answers":{}}"#, ANSWER[0], TYPED]), with(&[TYPED, ASKED[1]]));
        assert_eq!(says(&[r#"{"over":"toolu_2","gone":true}"#]), with(&[TYPED]));
        // Of what leave is asked for the last.
        const LEAVE: [&str; 2] = [r#"{"asks":"toolu_3","tool":"Bash","input":{"command":"ls"}}"#, r#"{"asks":"toolu_4","tool":"Bash","input":{"command":"pwd"}}"#];
        assert_eq!(says(&LEAVE), with(&[TYPED, LEAVE[1]]));
        // And of the modes.
        assert_eq!(says(&[r#"{"mode":"plan"}"#, r#"{"mode":"auto"}"#])[..2], [HERE[0], r#"{"mode":"auto"}"#]);
        assert_eq!(says(&[HERE[0]])[..2], HERE);
        // And how the servers stand now.
        assert_eq!(says(&[r#"{"servers":[]}"#, r#"{"servers":[{"name":"docs","state":"failed"}]}"#])[1], r#"{"servers":[{"name":"docs","state":"failed"}]}"#);
        assert_eq!(says(&[HERE[0]])[..2], HERE);
    }
}

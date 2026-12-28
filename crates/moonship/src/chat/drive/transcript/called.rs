//! What the conversation is called, as Claude Code writes it down in lines
//! of its own: by its person (`/rename`), else by Claude Code itself.

#[derive(Debug, Default)]
pub struct Called {
    person: Option<String>,
    made: Option<String>,
    told: Option<String>,
}

impl Called {
    /// One line of the transcript: most are none of these.
    pub(super) fn line(&mut self, line: &[u8]) {
        if !line.starts_with(br#"{"type":""#) {
            return;
        }
        if let Some((person, name)) = std::str::from_utf8(line).ok().and_then(crate::conversations::claude::called) {
            *(if person { &mut self.person } else { &mut self.made }) = Some(name);
        }
    }

    /// The name a person gave it.
    pub fn person(&self) -> Option<&str> {
        self.person.as_deref()
    }

    /// What it is called, where that is another than was said last.
    pub fn news(&mut self) -> Option<String> {
        let now = self.person.as_ref().or(self.made.as_ref())?;
        (self.told.as_ref() != Some(now)).then(|| self.told.insert(now.clone()).clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_of_its_person_goes_before_the_one_claude_code_made_and_is_said_once() {
        let mut called = Called::default();
        let mut hear = |line: &str| {
            called.line(line.as_bytes());
            called.news()
        };
        assert_eq!(hear(r#"{"type":"user","message":{"role":"user","content":"{\"type\":\"custom-title\"}"}}"#), None);
        assert_eq!(hear(r#"{"type":"ai-title","aiTitle":"Fix parser","sessionId":"s"}"#).as_deref(), Some("Fix parser"));
        assert_eq!(hear(r#"{"type":"ai-title","aiTitle":"Fix parser","sessionId":"s"}"#), None);
        assert_eq!(hear(r#"{"type":"custom-title","customTitle":"Son  satır\n","sessionId":"s"}"#).as_deref(), Some("Son satır"));
        assert_eq!(hear(r#"{"type":"ai-title","aiTitle":"Another","sessionId":"s"}"#), None);
        assert_eq!(hear(r#"{"type":"custom-title","customTitle":4}"#), None);
        assert_eq!(called.person(), Some("Son satır"));
    }
}

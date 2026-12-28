//! Words to the person that come as thinking. Some of Claude's models say what
//! they are at between their steps ("Run the setup script in your terminal.")
//! in a block of thinking, and Claude Code shows those as words. What tells
//! them from a thought of its own is the block's signature alone: bytes in
//! base64, of which one part names the kind, `narration` or `thinking`. It is
//! written down nowhere, so whatever does not read as known here stays a
//! thought: none may ever pass for words to the person.

/// Whether a block of thinking with this signature holds words to the person.
/// None is there while the block still streams.
pub fn narrates(signature: &str) -> bool {
    // As each begins that names its kind: a number, 4, then the part that
    // holds the rest.
    signature.starts_with("CAQS") && crate::resume::base64(signature.as_bytes()).is_some_and(|bytes| kind(&bytes) == Some(b"narration"))
}

/// The kind a signature names.
fn kind(bytes: &[u8]) -> Option<&[u8]> {
    let mut whole = Fields(bytes);
    whole.is(0x08)?;
    (whole.number()? == 4).then_some(())?;
    whole.is(0x12)?;
    let mut outer = Fields(whole.part()?);
    outer.is(0x0a)?;
    let mut fields = Fields(outer.part()?);
    while !fields.0.is_empty() {
        let tag = fields.number()?;
        match tag % 8 {
            0 => drop(fields.number()?),
            2 => {
                let part = fields.part()?;
                if tag == 0x42 {
                    return Some(part);
                }
            }
            _ => return None,
        }
    }
    None
}

/// What is left of bytes read field by field: a number has seven bits in each
/// byte, the lowest first, and a part its length before it.
struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    fn is(&mut self, tag: u8) -> Option<()> {
        let (first, rest) = self.0.split_first()?;
        self.0 = rest;
        (*first == tag).then_some(())
    }

    fn number(&mut self) -> Option<u64> {
        let mut number = 0;
        for shift in (0..63).step_by(7) {
            let (first, rest) = self.0.split_first()?;
            self.0 = rest;
            number |= u64::from(first & 0x7f) << shift;
            if first & 0x80 == 0 {
                return Some(number);
            }
        }
        None
    }

    fn part(&mut self) -> Option<&'a [u8]> {
        let length = usize::try_from(self.number()?).ok()?;
        let (part, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        Some(part)
    }
}

#[cfg(test)]
mod tests {
    use super::narrates;
    use crate::resume::encoded;

    const NARRATION: &str = "CAQSFgoRCBIYAjgBQgluYXJyYXRpb24SAQA=";
    const THINKING: &str = "CAQSFQoQCBIYAjgBQgh0aGlua2luZxIBAA==";

    #[test]
    fn words_to_the_person_are_told_by_their_signature_alone() {
        assert!(narrates(NARRATION));
        for other in [THINKING, "", "narration", "bmFycmF0aW9u", "CAQS", "CAQSFgoRCBIYAjgBQgluYXJyYXRpb24", "ErUBCkYIBxgCKkCd"] {
            assert!(!narrates(other), "{other}");
        }
    }

    #[test]
    fn a_signature_that_does_not_read_as_known_is_a_thoughts() {
        let told = |inner: &[u8]| {
            let part = |tag: u8, bytes: &[u8]| [&[tag, bytes.len() as u8], bytes].concat();
            encoded(&[&[0x08, 0x04], part(0x12, &part(0x0a, inner)).as_slice()].concat())
        };
        let named = |name: &[u8]| [&[0x42, name.len() as u8], name].concat();
        assert!(narrates(&told(&named(b"narration"))));
        // Behind other fields, a long number among them, and none of them
        // the kind though it says the word.
        assert!(narrates(&told(&[&[0x08, 0x92, 0x01, 0x12, 0x02, b'h', b'i'], named(b"narration").as_slice()].concat())));
        assert!(!narrates(&told(b"\x12\x09narration")));
        // The first that names one counts, to its last letter.
        assert!(!narrates(&told(&[named(b"thinking"), named(b"narration")].concat())));
        for name in [&b"narrations"[..], b"Narration", b""] {
            assert!(!narrates(&told(&named(name))), "{name:?}");
        }
        // Kinds of field nobody knows, and lengths past the end.
        assert!(!narrates(&told(&[&[0x0d, 0, 0, 0, 0], named(b"narration").as_slice()].concat())));
        assert!(!narrates(&told(b"\x42\x20narration")));
        assert!(!narrates(&told(b"\x42\xff\xff\xff\xff\xff\xff\xff\xff\x7fnarration")));
        // Another number at its head, and every piece of a true one.
        let whole = crate::resume::base64(NARRATION.as_bytes()).unwrap();
        for end in 0..whole.len() - 3 {
            assert!(!narrates(&encoded(&whole[..end])), "{end}");
        }
        assert!(!narrates(&encoded(&[&[0x08, 0x05], &whole[2..]].concat())));
    }
}

//! Start an interactive client in a separate, visible tab. Retries use
//! a receipt tied to the exact source, provider and optional grants.
use super::{Agent, Options};
use crate::wire::{Reader, Writer};
use std::collections::VecDeque;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tab {
    pub parent: u32,
    pub folder: String,
    pub agent: Agent,
    pub options: Options,
    pub key: String,
}

impl Tab {
    pub fn write(&self, w: &mut Writer) {
        let bits = u32::from(self.options.browser)
            | (u32::from(self.options.questions) << 1)
            | (u32::from(self.options.review) << 2);
        w.u32(self.parent)
            .str(&self.folder)
            .str(self.agent.name())
            .u32(bits)
            .str(&self.key);
    }

    pub fn read(r: &mut Reader<'_>) -> Option<Self> {
        let parent = r.u32()?;
        let folder = r.str()?;
        let agent = Agent::named(&r.str()?)?;
        let flags = r.u32()?;
        let key = r.str()?;
        let options = Options {
            browser: flags & 1 != 0,
            questions: flags & 2 != 0,
            review: flags & 4 != 0,
        };
        if parent == 0
            || !folder.starts_with('/')
            || folder.len() > 16_384
            || folder.chars().any(char::is_control)
            || flags & !7 != 0
            || (options.questions && agent == Agent::OpenCode)
            || !valid(&key)
        {
            return None;
        }
        Some(Self {
            parent,
            folder,
            agent,
            options,
            key,
        })
    }

    fn digest(&self) -> [u8; 32] {
        let mut w = Writer::default();
        self.write(w.tag(54));
        crate::sys::sha256(&w.finish())
    }
}

fn valid(key: &str) -> bool {
    key.len() == 32
        && key
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

// Only receipts, digests and ids are kept across a live handoff. This
// never stores provider arguments or grants replay authority after reboot.
const LIMIT: usize = 256;
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct Recent(VecDeque<(String, [u8; 32], u32)>);

impl Recent {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn lookup(&self, tab: &Tab) -> Result<Option<u32>, String> {
        let Some((_, digest, id)) = self.0.iter().find(|(key, _, _)| key == &tab.key) else {
            return Ok(None);
        };
        if *digest != tab.digest() {
            return Err("This request belongs to a different tab. Start a new request.".into());
        }
        Ok(Some(*id))
    }

    pub fn record(&mut self, tab: &Tab, id: u32) {
        if self.0.len() >= LIMIT {
            self.0.pop_front();
        }
        self.0.push_back((tab.key.clone(), tab.digest(), id));
    }

    pub fn write(&self, w: &mut Writer) {
        w.u32(self.0.len() as u32);
        for (key, digest, id) in &self.0 {
            w.str(key).bytes(digest).u32(*id);
        }
    }

    pub fn read(r: &mut Reader<'_>) -> Option<Self> {
        let count = r.count(12)?;
        let mut seen = Self::default();
        for _ in 0..count {
            let (key, digest, id) = (r.text()?, r.bytes()?, r.u32()?);
            // One that cannot be costs no other.
            let Ok(digest) = digest.try_into() else { continue };
            if valid(&key) && id != 0 && !seen.0.iter().any(|(old, _, _)| old == &key) {
                seen.0.push_back((key, digest, id));
            }
        }
        seen.0.drain(..seen.0.len().saturating_sub(LIMIT));
        Some(seen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn receipts_are_bounded_and_confined_to_one_exact_request() {
        let tab = |i| Tab {
            parent: 1,
            folder: "/Users/test/project".into(),
            agent: Agent::Pi,
            options: Options::default(),
            key: format!("{i:032x}"),
        };
        let mut recent = Recent::default();
        for i in 1..=257 {
            recent.record(&tab(i), i + 1);
        }
        assert_eq!(recent.lookup(&tab(1)), Ok(None));
        assert_eq!(recent.lookup(&tab(2)), Ok(Some(3)));
        let mut retry = tab(2);
        retry.options.review = true;
        assert!(recent.lookup(&retry).is_err());
        retry.options.review = false;
        retry.options.questions = true;
        assert!(recent.lookup(&retry).is_err());
        let mut w = Writer::default();
        recent.write(w.tag(0));
        let raw = w.finish();
        assert!(!raw.windows(7).any(|w| w == b"project"));
        assert_eq!(Recent::read(&mut Reader(&raw[5..])), Some(recent));
        assert!(Recent::read(&mut Reader(&raw[5..raw.len() - 1])).is_none());
    }
}

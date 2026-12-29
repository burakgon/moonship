//! Supplemental attention for a program that keeps working after asking
//! for input. A local hook reports opaque keys, never the prompt or reply.
//! A signal of an agent's own may say in words what the person is to do
//! somewhere else ([`waits`]).
mod events;
mod setup;
pub mod waits;
pub use setup::{enabled, run};
pub(crate) use setup::spec;

use crate::sys::{self, Pid};
use crate::wire::{self, Reader, Writer};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::time::{Duration, Instant};

const MAX_ITEMS: usize = 128;
const RECENT: usize = 2 * MAX_ITEMS;
type Key = [u8; 32];

#[derive(PartialEq, Eq, Debug)]
pub enum Change {
    Opened(Vec<Key>),
    Submitted(Vec<Key>),
    End,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Provider {
    Codex,
    Claude,
    Local,
    /// The program that shows a Terminal's conversation as a chat, for what
    /// is asked in that and the agent's own Status does not tell.
    Chat,
}
impl Provider {
    fn read(r: &mut Reader<'_>) -> Option<Self> {
        Some(match r.u32()? {
            0 => Self::Codex,
            1 => Self::Claude,
            2 => Self::Local,
            3 => Self::Chat,
            _ => return None,
        })
    }
}

#[derive(PartialEq, Eq, Debug)]
pub struct Event {
    provider: Provider,
    thread: Key,
    change: Change,
    /// What the person reads of it, where it says so. A Core of before 0.52
    /// refuses such an event whole.
    says: Option<waits::Says>,
}

impl Event {
    /// Whether the program tells it that shows the conversation as a chat.
    pub fn of_a_chat(&self) -> bool {
        self.provider == Provider::Chat
    }
    /// Whether a command of its agent's tells it (`moonship signal`).
    pub fn of_a_command(&self) -> bool {
        self.provider == Provider::Local
    }
    pub fn write(&self, w: &mut Writer) {
        w.u32(self.provider as u32).bytes(&self.thread);
        match &self.change {
            Change::End => {
                w.u32(0);
            }
            Change::Opened(ids) | Change::Submitted(ids) => {
                w.u32(if matches!(self.change, Change::Opened(_)) {
                    1
                } else {
                    2
                })
                .u32(ids.len() as u32);
                for id in ids {
                    w.bytes(id);
                }
            }
        }
        if let Some(says) = &self.says {
            says.write(w);
        }
    }
    pub fn read(r: &mut Reader<'_>) -> Option<Self> {
        let provider = Provider::read(r)?;
        let thread = r.bytes()?.try_into().ok()?;
        let kind = r.u32()?;
        let change = match kind {
            0 => Change::End,
            1 | 2 => {
                let n = r.u32()? as usize;
                if !(1..=MAX_ITEMS).contains(&n) {
                    return None;
                }
                let ids = (0..n)
                    .map(|_| r.bytes()?.try_into().ok())
                    .collect::<Option<Vec<Key>>>()?;
                if kind == 1 {
                    Change::Opened(ids)
                } else {
                    Change::Submitted(ids)
                }
            }
            _ => return None,
        };
        let says = match r.0 {
            [] => None,
            _ => Some(waits::Says::read(r)?),
        };
        Some(Self {
            provider,
            thread,
            change,
            says,
        })
    }
}

/// A hook runs outside the terminal UI. It must not delay input or start
/// Moonship, even with malformed input or a Core from an earlier release.
pub fn hook(provider: Provider) {
    let _ = forward(provider, Instant::now() + Duration::from_millis(500));
}
fn forward(provider: Provider, deadline: Instant) -> Option<()> {
    let id = std::env::var("MOONSHIP_TERMINAL")
        .ok()?
        .parse::<u32>()
        .ok()?;
    let raw = crate::claude::event(deadline)?;
    let event = match provider {
        Provider::Codex => events::read(&raw)?,
        Provider::Claude => events::claude(&raw)?,
        Provider::Local | Provider::Chat => return None,
    };
    let mut stream = crate::cli::connect_running().ok()??;
    let left = deadline
        .checked_duration_since(Instant::now())
        .filter(|d| !d.is_zero())?;
    stream.set_write_timeout(Some(left)).ok()?;
    stream.set_read_timeout(Some(left)).ok()?;
    wire::send(
        &mut stream,
        &wire::Request::QuestionEvent { id, event }.encode(),
    )
    .ok()?;
    let _ = wire::receive(&mut stream, 4096);
    Some(())
}

/// What keeps an agent's command apart from the rest of the computer, as Codex
/// does on Linux, and ends with it: no more a program of its own than a shell.
/// Linux cuts a name after fifteen letters.
const WRAPS: [&str; 3] = ["bwrap", "codex-linux-sandbox", "codex-linux-san"];

/// Bind to the reporting program through its command interpreters.
/// A claimed Terminal number cannot
/// change this ancestry or assert a conversation on another machine.
impl Event {
    pub fn source(&self, mut pid: Pid, top: Pid) -> Option<(Pid, u64)> {
        if self.provider == Provider::Chat {
            return Some((pid, sys::process(pid)?.started));
        }
        pid = sys::process(pid)?.parent;
        for _ in 0..8 {
            if pid <= 1 {
                return None;
            }
            let p = sys::process(pid)?;
            let passes = crate::core::SHELLS.contains(&p.name.as_str()) || self.provider == Provider::Local && WRAPS.contains(&p.name.as_str());
            if match self.provider {
                Provider::Codex => p.name == "codex",
                Provider::Claude => matches!(p.name.as_str(), "claude" | "claude-code" | "node"),
                Provider::Local | Provider::Chat => pid == top || !passes,
            } {
                return Some((pid, p.started));
            }
            if !passes {
                return None;
            }
            pid = p.parent;
        }
        None
    }
}

/// Groups can overlap, even when an agent invokes another provider
/// in the same Terminal. A turn ending retires only its own reminders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Source {
    pid: Pid,
    started: u64,
    provider: Provider,
    thread: Key,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Pending {
    revision: u64,
    groups: BTreeMap<Source, BTreeSet<Key>>,
    /// Of those that say what they wait for, the words.
    says: waits::Words,
}
impl Pending {
    fn count(&self) -> usize {
        self.groups.values().map(BTreeSet::len).sum()
    }
    fn changed(&mut self) {
        let mut nonce = [0; 8];
        self.revision = if sys::random(&mut nonce).is_ok() {
            u64::from_le_bytes(nonce).max(1)
        } else {
            self.revision.wrapping_add(1).max(1)
        };
    }
}

/// Kept only by the live Keeper. A reboot deliberately restores none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Open {
    active: BTreeMap<u32, Pending>,
    // A hook may be retried after the user submitted one or all of its
    // questions. These digests refer to the originating process and item,
    // including across a Core handoff. They never go in the reboot file.
    closed: BTreeMap<u32, VecDeque<Key>>,
    /// The last of those with words that ended, for who waits for that.
    over: BTreeMap<u32, VecDeque<waits::Over>>,
}
impl Source {
    fn digest(self, item: Key) -> Key {
        let mut w = Writer::default();
        w.tag(1)
            .u32(self.pid as u32)
            .u64(self.started)
            .u32(self.provider as u32)
            .bytes(&self.thread)
            .bytes(&item);
        sys::sha256(&w.finish())
    }
}

impl Open {
    pub fn is_empty(&self) -> bool {
        self.active.is_empty() && self.closed.is_empty() && self.over.is_empty()
    }
    pub fn count(&self, id: u32) -> u32 {
        self.active.get(&id).map_or(0, |p| p.count() as u32)
    }
    pub fn sources(&self) -> Vec<(u32, Pid, u64)> {
        let mut sources: Vec<_> = self
            .active
            .iter()
            .flat_map(|(&id, p)| p.groups.keys().map(move |s| (id, s.pid, s.started)))
            .collect();
        sources.dedup();
        sources
    }
    pub fn revision(&self, id: u32) -> u64 {
        self.active.get(&id).map_or(0, |p| p.revision)
    }
    pub fn clear(&mut self, id: u32) -> bool {
        self.closed.remove(&id);
        self.over.remove(&id);
        self.active.remove(&id).is_some()
    }
    fn remember(&mut self, id: u32, key: Source, items: impl IntoIterator<Item = Key>) {
        let recent = self.closed.entry(id).or_default();
        for item in items {
            let hash = key.digest(item);
            if recent.contains(&hash) {
                continue;
            }
            if recent.len() == RECENT {
                recent.pop_front();
            }
            recent.push_back(hash);
        }
    }
    pub fn dismiss(&mut self, id: u32) {
        if let Some(p) = self.active.remove(&id) {
            for says in p.says.into_values() {
                self.ended(id, says, false);
            }
            for (k, items) in p.groups {
                self.remember(id, k, items);
            }
        }
    }
    pub fn forget(&mut self, id: u32, pid: Pid, started: u64) -> bool {
        let Some(p) = self.active.get_mut(&id) else {
            return false;
        };
        let n = p.groups.len();
        p.groups.retain(|k, _| k.pid != pid || k.started != started);
        let gone: Vec<_> = p.says.extract_if(.., |k, _| !p.groups.contains_key(k)).collect();
        let changed = self.finish(id, n);
        for (_, says) in gone {
            self.ended(id, says, false);
        }
        changed
    }
    fn finish(&mut self, id: u32, before: usize) -> bool {
        let p = self.active.get_mut(&id).unwrap();
        if p.groups.len() == before {
            return false;
        }
        if p.groups.is_empty() {
            self.active.remove(&id);
        } else {
            p.changed();
        }
        true
    }
    pub fn apply(&mut self, id: u32, pid: Pid, started: u64, event: Event) -> Result<bool, String> {
        let key = Source {
            pid,
            started,
            provider: event.provider,
            thread: event.thread,
        };
        if let Change::Opened(ids) = event.change {
            let old = self.active.get(&id);
            let mut items = old
                .and_then(|p| p.groups.get(&key))
                .cloned()
                .unwrap_or_default();
            let before = items.len();
            let closed = self.closed.get(&id);
            items.extend(
                ids.into_iter()
                    .filter(|&item| closed.is_none_or(|v| !v.contains(&key.digest(item)))),
            );
            if items.len() == before {
                // Told again in other words, it is still the same one.
                let says = self.active.get_mut(&id).and_then(|p| p.says.get_mut(&key));
                return Ok(match (says, event.says) {
                    (Some(old), Some(new)) => old.reword(new),
                    _ => false,
                });
            }
            if old.map_or(0, Pending::count) + items.len() - before > MAX_ITEMS {
                return Err(format!(
                    "a Terminal can have up to {MAX_ITEMS} open questions"
                ));
            }
            let p = self.active.entry(id).or_insert_with(|| Pending {
                revision: 0,
                groups: BTreeMap::new(),
                says: waits::Words::new(),
            });
            p.groups.insert(key, items);
            if let Some(says) = event.says {
                p.says.insert(key, says);
            }
            p.changed();
            return Ok(true);
        }
        let Some(p) = self.active.get_mut(&id) else {
            return Ok(false);
        };
        let n = p.groups.len();
        let Some(items) = p.groups.get_mut(&key) else {
            return Ok(false);
        };
        if let Change::Submitted(ids) = event.change {
            let retired = ids
                .into_iter()
                .filter(|item| items.remove(item))
                .collect::<Vec<_>>();
            if retired.is_empty() {
                return Ok(false);
            }
            let says = if items.is_empty() {
                p.groups.remove(&key);
                let says = p.says.remove(&key);
                self.finish(id, n);
                says
            } else {
                p.changed();
                None
            };
            if let Some(says) = says {
                self.ended(id, says, false);
            }
            self.remember(id, key, retired);
            return Ok(true);
        }
        let says = p.says.remove(&key);
        if let Some(retired) = p.groups.remove(&key) {
            self.remember(id, key, retired);
        }
        let changed = self.finish(id, n);
        if let Some(says) = says {
            self.ended(id, says, false);
        }
        Ok(changed)
    }
    pub fn write(&self, w: &mut Writer) {
        w.u32(self.active.len() as u32);
        for (&id, p) in &self.active {
            w.u32(id).u64(p.revision).u32(p.groups.len() as u32);
            for (key, items) in &p.groups {
                w.u32(key.pid as u32)
                    .u64(key.started)
                    .u32(key.provider as u32)
                    .bytes(&key.thread)
                    .u32(items.len() as u32);
                for item in items {
                    w.bytes(item);
                }
            }
        }
        w.u32(self.closed.len() as u32);
        for (&id, closed) in &self.closed {
            w.u32(id).u32(closed.len() as u32);
            for hash in closed {
                w.bytes(hash);
            }
        }
    }
    pub fn read(r: &mut Reader<'_>, with_receipts: bool) -> Option<Self> {
        let mut out = Self::default();
        for _ in 0..r.u32()? {
            let (id, revision, n) = (r.u32()?, r.u64()?, r.u32()? as usize);
            if id == 0 || revision == 0 || !(1..=MAX_ITEMS).contains(&n) {
                return None;
            }
            let mut groups = BTreeMap::new();
            let mut remaining = MAX_ITEMS;
            for _ in 0..n {
                let key = Source {
                    pid: r.u32()? as Pid,
                    started: r.u64()?,
                    provider: Provider::read(r)?,
                    thread: r.bytes()?.try_into().ok()?,
                };
                let count = r.u32()? as usize;
                if key.pid <= 1 || count == 0 {
                    return None;
                }
                remaining = remaining.checked_sub(count)?;
                let items = (0..count)
                    .map(|_| r.bytes()?.try_into().ok())
                    .collect::<Option<BTreeSet<Key>>>()?;
                if items.len() != count || groups.insert(key, items).is_some() {
                    return None;
                }
            }
            let pending = Pending {
                revision,
                groups,
                says: waits::Words::new(),
            };
            if out.active.insert(id, pending).is_some() {
                return None;
            }
        }
        if with_receipts {
            for _ in 0..r.u32()? {
                let (id, n) = (r.u32()?, r.u32()? as usize);
                if id == 0 || !(1..=RECENT).contains(&n) {
                    return None;
                }
                let recent = (0..n)
                    .map(|_| r.bytes()?.try_into().ok())
                    .collect::<Option<VecDeque<Key>>>()?;
                if out.closed.insert(id, recent).is_some() {
                    return None;
                }
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_terminal_and_the_hook_only_call_for_attention_once_but_approvals_still_count() {
        use vt::{Kind::*, Status::*};
        for first in [true, false] {
            let mut layout = crate::layout::Layout::default();
            layout.add(8);
            if first {
                layout.judge_record(8, Some(Blocked), Some(Question));
            }
            let input = Event {
                provider: Provider::Local,
                thread: [6; 32],
                change: Change::Opened(vec![[7; 32]]),
                says: None,
            };
            assert!(layout.questions.apply(8, 11, 17, input).unwrap());
            layout.new_questions(8, first);
            if !first {
                layout.judge_record(8, Some(Blocked), Some(Question));
            }
            assert_eq!(layout.marks(8), 1);
            layout.judge(8, Some(Working));
            layout.judge_record(8, Some(Blocked), Some(Permission));
            assert_eq!(layout.marks(8), 2);
        }
    }

    #[test]
    fn overlapping_providers_with_identical_ids_are_independent_and_closed_items_are_bounded() {
        let mut open = Open::default();
        let event = |provider, change| Event {
            provider,
            thread: [4; 32],
            change,
            says: None,
        };
        for source in [Provider::Codex, Provider::Claude, Provider::Local] {
            assert!(
                open.apply(8, 3, 12, event(source, Change::Opened(vec![[1; 32]])))
                    .unwrap()
            );
        }
        assert_eq!(open.count(8), 3);
        assert!(
            open.apply(8, 3, 12, event(Provider::Claude, Change::End))
                .unwrap()
        );
        assert_eq!(open.count(8), 2);
        assert!(open.forget(8, 3, 12));
        assert_eq!(open.count(8), 0);
        for i in 0..RECENT * 2 {
            let item = sys::sha256(&i.to_be_bytes());
            assert!(
                open.apply(8, 4, 11, event(Provider::Local, Change::Opened(vec![item])))
                    .unwrap()
            );
            open.dismiss(8);
            assert!(
                !open
                    .apply(8, 4, 11, event(Provider::Local, Change::Opened(vec![item])))
                    .unwrap()
            );
        }
        assert_eq!(open.closed.get(&8).unwrap().len(), RECENT);
        assert_eq!(open.revision(8), 0);
        let mut w = Writer::default();
        open.write(w.tag(1));
        let bytes = w.finish();
        let saved = Open::read(&mut Reader(&bytes[5..]), true).unwrap();
        assert_eq!(saved, open);
        assert!(Open::read(&mut Reader(&bytes[5..bytes.len() - 1]), true).is_none());
    }

    #[test]
    fn questions_are_per_item_thread_and_process_and_survive_only_a_live_handoff() {
        let mut layout = crate::layout::Layout::default();
        layout.add(8);
        let added = || Event {
            provider: Provider::Local,
            thread: [3; 32],
            change: Change::Opened(vec![[4; 32], [5; 32]]),
            says: None,
        };
        let answer = || Event {
            provider: Provider::Local,
            thread: [3; 32],
            change: Change::Submitted(vec![[5; 32]]),
            says: None,
        };
        assert!(layout.questions.apply(8, 3, 12, added()).unwrap());
        assert!(!layout.questions.apply(8, 3, 12, added()).unwrap());
        assert!(!layout.questions.apply(8, 3, 13, answer()).unwrap());
        assert!(!layout.questions.apply(8, 4, 12, answer()).unwrap());
        assert!(!layout.questions.apply(9, 3, 12, answer()).unwrap());
        assert_eq!(layout.questions.count(8), 2);
        let before = layout.questions.revision(8);
        assert!(layout.questions.apply(8, 3, 12, answer()).unwrap());
        assert!(!layout.questions.apply(8, 3, 12, answer()).unwrap());
        assert_eq!(layout.questions.count(8), 1);
        assert_ne!(before, layout.questions.revision(8));
        assert!(layout.restorable().questions.is_empty());
        let bytes = layout.encode();
        let mut recovered = crate::layout::Layout::decode(&bytes).unwrap();
        assert_eq!(layout, recovered);
        assert!(!recovered.questions.apply(8, 3, 12, added()).unwrap());
        assert!(
            !recovered
                .questions
                .apply(
                    8,
                    3,
                    12,
                    Event {
                        provider: Provider::Local,
                        thread: [6; 32],
                        change: Change::End,
                        says: None
                    }
                )
                .unwrap()
        );
        assert!(
            recovered
                .questions
                .apply(
                    8,
                    3,
                    12,
                    Event {
                        provider: Provider::Local,
                        thread: [3; 32],
                        change: Change::End,
                        says: None
                    }
                )
                .unwrap()
        );
        assert_eq!(recovered.questions.count(8), 0);
        assert_eq!(recovered.questions.revision(8), 0);
        assert!(!recovered.questions.apply(8, 3, 12, added()).unwrap());
        assert!(recovered.questions.apply(8, 3, 13, added()).unwrap());
        assert!(recovered.questions.apply(8, 4, 12, added()).unwrap());
        assert_eq!(recovered.questions.count(8), 4);
        recovered.questions.dismiss(8);
        assert!(!recovered.questions.apply(8, 3, 13, added()).unwrap());
        layout.remove(8);
        assert!(layout.questions.is_empty());
    }
}

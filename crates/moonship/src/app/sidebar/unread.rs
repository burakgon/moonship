//! A conversation its person marked as unread: it stands in the list as an
//! answer nobody read does, until they open it again. The computer it is on
//! keeps that, for every window and phone. The window it is in front of leaves
//! it so, though they look at it.
use super::*;
use crate::rows::Row;

/// One marked as unread while it was in front; and since when its computer is
/// waited for to tell so, until it did.
#[derive(Debug, Clone, Copy)]
pub(super) struct Held {
    id: u32,
    asked: Option<Instant>,
}

/// For how long that is waited for: a computer that refused tells nothing.
const TOLD: Duration = Duration::from_secs(15);

impl Bar {
    /// Leaves conversation `id` unread while it stays in front, or none.
    pub fn hold_unread(&mut self, id: Option<u32>) {
        self.left_unread = id.map(|id| Held { id, asked: Some(Instant::now()) });
        self.lay_out(self.size, self.scale);
    }

    pub(super) fn is_held(&self, id: u32) -> bool {
        self.left_unread.is_some_and(|held| held.id == id)
    }

    /// The Core told which are unseen: one that is not any more, as it was
    /// read on a phone or works again, is as any other.
    pub(super) fn follow_held(&mut self) {
        let unseen = |id: u32| self.sidebar.unseen.contains(&id);
        self.left_unread = self.left_unread.and_then(|held| match held.asked {
            _ if unseen(held.id) => Some(Held { asked: None, ..held }),
            Some(since) if since.elapsed() < TOLD => Some(held),
            _ => None,
        });
    }

    /// Whether this computer knows what 0.51 says of the rows.
    pub fn tells_said(&self) -> bool {
        self.sidebar.said.is_some()
    }

    /// Whether the conversation in Terminal `id` can be asked something of
    /// itself here, and if so whether its chat follows an agent there. None of
    /// a computer whose Moonship is older than 0.52: one that knows less than
    /// it is asked says so itself.
    pub fn asked_of(&self, id: u32) -> Option<bool> {
        let there = self.tells_said() && self.has_terminal(id) && self.facts.get(&id).is_some_and(|facts| facts.exited.is_none());
        let follow = self.chat_of(id).is_none();
        (there && (!follow || self.talks().iter().any(|(terminal, _)| *terminal == id))).then_some(follow)
    }

    /// Whether a conversation of this computer that rests is unread. None of
    /// one that works, asks, failed or ended: its row tells that.
    pub fn unread(&self, id: u32) -> Option<bool> {
        let facts = self.agent(id).filter(|facts| facts.exited.is_none() && !facts.inferred && facts.sleep != crate::asleep::WAKING)?;
        matches!(facts.attention_status(), "idle" | "done").then(|| self.needs(id))
    }

    /// Whether no rule marks a row of this computer as Done.
    pub fn is_kept(&self, row: &Row) -> bool {
        let line = crate::rows::kept_line(&row.word());
        self.sidebar.said.iter().flatten().any(|said| *said == line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(unseen: &[u32], status: &str) -> Bar {
        let mut bar = Bar::new(Default::default());
        bar.sidebar.rows = vec![Node::Terminal(1), Node::Terminal(2)];
        for id in [1, 2] {
            bar.facts.insert(id, Facts { id, app: "claude".into(), program: "claude".into(), status: status.into(), ..Facts::default() });
        }
        bar.sidebar.unseen = unseen.to_vec();
        bar
    }

    #[test]
    fn one_marked_as_unread_stays_so_while_it_is_in_front_and_is_read_once_it_is_opened_again() {
        let mut bar = told(&[], "done");
        bar.look(Some(1));
        bar.hold_unread(Some(1));
        // Its computer tells it a moment later.
        assert_eq!((bar.needs(1), bar.seen()), (false, None));
        bar.follow_held();
        bar.sidebar.unseen = vec![1];
        bar.follow_held();
        assert_eq!((bar.needs(1), bar.seen(), bar.unread(1)), (true, None, Some(true)));
        // Another window or another program in front, and back.
        bar.look(None);
        bar.look(Some(1));
        assert_eq!((bar.needs(1), bar.seen()), (true, None));
        // Another conversation, and back: they have read it.
        bar.look(Some(2));
        assert!(bar.needs(1) && !bar.needs(2));
        bar.look(Some(1));
        assert_eq!((bar.needs(1), bar.seen()), (false, Some(1)));
        // A press on its row while it is in front opens it too.
        bar.hold_unread(Some(1));
        bar.look_at(1);
        assert_eq!(bar.seen(), Some(1));
        // Read on a phone meanwhile, the next answer is as any.
        bar.hold_unread(Some(1));
        bar.follow_held();
        bar.sidebar.unseen.clear();
        bar.follow_held();
        bar.sidebar.unseen = vec![1];
        assert_eq!((bar.needs(1), bar.seen()), (false, Some(1)));
    }

    #[test]
    fn only_one_at_rest_is_marked_so() {
        assert_eq!((told(&[], "idle").unread(1), told(&[1], "done").unread(1)), (Some(false), Some(true)));
        for status in ["working", "blocked", "error"] {
            assert_eq!(told(&[1], status).unread(1), None, "{status}");
        }
        let mut bar = told(&[], "idle");
        bar.facts.get_mut(&1).unwrap().exited = Some(0);
        assert_eq!((bar.unread(1), bar.unread(9)), (None, None));
        // A computer of before says nothing of it.
        assert!(!bar.tells_said() && !bar.is_kept(&Row::Terminal(1)));
        bar.sidebar.said = Some(vec!["kept 1".into(), "folded 2".into()]);
        assert!(bar.tells_said() && bar.is_kept(&Row::Terminal(1)) && !bar.is_kept(&Row::Terminal(2)));
    }
}

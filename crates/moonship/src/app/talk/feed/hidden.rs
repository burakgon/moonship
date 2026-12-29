//! Rows of a kind that no chat is to show (0.54): `settings/hides.rs`. A step
//! goes from sight once it ended well; what runs, failed or was not allowed
//! never does. An open turn says at its end how many of its steps are not
//! there, and a press shows them in it.

use super::*;
use crate::settings::hides::RowKind;

/// The part of a turn's row that says so.
pub(super) const PART: u8 = 22;

/// The kind of a step or a thought.
fn kind(item: &Item) -> Option<RowKind> {
    match item.kind.as_str() {
        "thought" => Some(RowKind::Thoughts),
        "step" => RowKind::of_step(item.str("verb")),
        _ => None,
    }
}

impl Opened {
    /// The kind of `item`, where that is hidden and it ended well.
    pub fn hides_kind(&self, item: &Item) -> Option<RowKind> {
        let well = !doing(item) && !went_wrong(item) && !mended::bad(&item.j) && item.inside.is_none();
        kind(item).filter(|kind| well && self.hides.has(*kind))
    }
}

/// The kind of row `row` is, where its kind can be hidden, `item` being what
/// it is of.
pub fn kind_at(row: &Row, item: &Item) -> Option<RowKind> {
    match &row.body {
        Body::Summary { .. } | Body::Named { .. } => Some(RowKind::Files),
        Body::Ran { .. } | Body::WhatRan { .. } => Some(RowKind::Ran),
        Body::Step { .. } if row.part == 0 => kind(item).filter(|_| item.inside.is_none()),
        _ => None,
    }
}

impl<'a> Builder<'a> {
    /// `inside` without what is hidden, and what that is. In a turn that shows
    /// it all the same everything stays, and what would be hidden is told too.
    pub(super) fn without_hidden(&self, inside: &[&'a Item]) -> (Vec<&'a Item>, Vec<&'a Item>) {
        let known = self.opened;
        // The last word on a file, or what a person opened, stays.
        let hides = |item: &&'a Item| known.hides_kind(item).is_some() && !known.steps.contains(&item.id) && !known.thoughts.contains(&item.id);
        let hidden: Vec<&'a Item> = inside.iter().copied().filter(hides).collect();
        let revealed = hidden.iter().any(|item| item.turn.as_ref().is_some_and(|turn| known.revealed.contains(turn)));
        if hidden.is_empty() || revealed {
            return (inside.to_vec(), hidden);
        }
        (inside.iter().copied().filter(|item| !hides(item)).collect(), hidden)
    }

    /// The line at the end of a turn's steps that says how many are hidden.
    pub(super) fn say_hidden(&mut self, hidden: &[&'a Item]) {
        // Thoughts that ended have no words of their own more often than not:
        // only what was done is counted.
        let n = hidden.iter().filter(|item| item.kind == "step").count();
        let Some(last) = hidden.iter().rfind(|item| item.kind == "step") else { return };
        let Some(turn) = &last.turn else { return };
        let open = self.opened.revealed.contains(turn);
        let label = format!("{} hidden", of_steps(n));
        self.push(last, PART, Kind::Step, 28., 0., self.width, Body::Fold { label, open, warn: false }, Some(Act::Hidden(turn.clone())));
    }

    /// Whether the line of what ran under a turn is hidden: never one that
    /// says something is wrong, or runs.
    pub(super) fn hides_ran(&self, ran: &crate::chat::js::J) -> bool {
        self.opened.hides.has(RowKind::Ran) && matches!(ran.str("line"), None | Some("passed" | "none"))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::conversation;
    use super::*;
    use crate::settings::hides::Hides;

    fn shown(items: &str, end: &str, opened: &Opened) -> Vec<String> {
        let c = conversation(&[&format!(r#"{{"n":1,"set":[{{"id":"t","kind":"turn","at":1,"began":1000{end}}},{items}]}}"#)]);
        build(&c, &mut Cache::default(), opened, 600., 2000.).rows.iter().map(words).collect()
    }

    const WORK: &str = r#"{"id":"u","kind":"user","turn":"t","at":2,"text":"Look at it."},{"id":"a","kind":"text","turn":"t","at":3,"text":"I look first."},{"id":"b","kind":"step","turn":"t","at":4,"verb":"read","title":"Read","what":"a.rs","state":"done"},{"id":"c","kind":"step","turn":"t","at":5,"verb":"run","title":"Ran","what":"make","state":"done"},{"id":"d","kind":"step","turn":"t","at":6,"verb":"run","title":"Ran","what":"make test","state":"failed"},{"id":"e","kind":"text","turn":"t","at":7,"text":"It is done."}"#;

    #[test]
    fn a_kind_that_is_hidden_goes_but_for_what_failed_and_its_line_brings_it_back() {
        let mut opened = Opened { hides: Hides::parse("reads commands"), turns: ["t".to_owned()].into(), ..Opened::default() };
        let rows = shown(WORK, r#","end":"done","ms":9000,"steps":3"#, &opened);
        assert!(!rows.iter().any(|row| row.contains("a.rs") || row.ends_with("make")), "{rows:?}");
        assert!(rows.iter().any(|row| row.contains("make test")) && rows.iter().any(|row| row == "2 steps hidden"), "{rows:?}");
        opened.revealed.insert("t".into());
        let rows = shown(WORK, r#","end":"done","ms":9000,"steps":3"#, &opened);
        assert!(rows.iter().any(|row| row.contains("a.rs")) && rows.iter().any(|row| row == "2 steps hidden"), "{rows:?}");
    }

    #[test]
    fn only_the_last_answer_of_a_turn_shows_where_that_is_all_one_wants() {
        let mut opened = Opened { shows: Steps::Answers, ..Opened::default() };
        assert_eq!(shown(WORK, r#","end":"done","ms":9000,"steps":3"#, &opened).iter().filter(|row| !row.is_empty()).cloned().collect::<Vec<_>>(), ["Look at it.", "It is done."]);
        // At work: what was asked alone.
        assert_eq!(shown(WORK, "", &opened), ["Look at it."]);
        // What a find led to.
        opened.read.insert("a".into());
        assert_eq!(shown(WORK, "", &opened), ["Look at it.", "I look first."]);
    }
}

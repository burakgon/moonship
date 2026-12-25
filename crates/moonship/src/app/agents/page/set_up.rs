//! How Moonship is set up in the agents of a computer, on its page: a row of
//! each profile's, with the button that mends what is not as it should be,
//! and the quiet line under the list where some have nothing of it.
use super::*;
use crate::app::setting_up::State;

/// What can be pressed of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Set {
    /// Of a profile, by its id: what is missing in it is put there, also
    /// where it was taken away.
    Put(String),
    /// Of a file that was changed, by its path there: it stays as it is, or
    /// Moonship's goes in its place.
    Keep(String),
    Use(String),
    /// Of a profile of Codex: its own page, on which the person says whether
    /// it may run Moonship's hook.
    Approve(String),
    /// The card that asks about every computer.
    All,
    /// Moonship goes out of the agents there, once the person said so.
    Away,
}

impl Set {
    pub(super) fn word(&self) -> &'static str {
        match self {
            Set::Put(_) => "set-up",
            Set::Keep(_) => "set-up-keep",
            Set::Use(_) => "set-up-use",
            Set::Approve(_) => "set-up-approve",
            Set::All => "set-up-all",
            Set::Away => "take-away",
        }
    }
}

/// What the row of a profile says, in its ink, and its buttons.
type Says = (String, Ink, Vec<(Set, &'static str)>);

fn says(row: &crate::app::setting_up::Row) -> Says {
    let part = if row.part.is_empty() { "skill" } else { row.part.as_str() };
    let mends = |words: &'static str| vec![(Set::Put(row.id.clone()), words)];
    let theirs = |keep: &'static str| vec![(Set::Keep(row.path.clone()), keep), (Set::Use(row.path.clone()), "Use Moonship’s")];
    match row.state {
        State::Set => ("Set up".to_owned(), Ink::Label, vec![]),
        State::Never => ("Not set up".to_owned(), Ink::Label, mends("Set Up")),
        State::Gone => (format!("Its {part} was taken away."), Ink::Label, mends("Put It Back")),
        State::Changed if row.anothers => (format!("Another {part} named moonship is there."), Ink::Label, theirs("Keep It")),
        State::Changed => (format!("You changed its {part}."), Ink::Label, theirs("Keep Mine")),
        State::Cannot => (format!("Its {part} was not set up: {}", row.why), Ink::Blocked, mends("Try Again")),
        State::Asks => ("Codex asks once whether it may run Moonship’s hook.".to_owned(), Ink::Label, vec![(Set::Approve(row.id.clone()), "Approve in Codex…")]),
        State::Later => ("Update Moonship to see this".to_owned(), Ink::Secondary, vec![]),
    }
}

impl Agents {
    /// The row of a profile that says how Moonship is set up in it: none on
    /// a computer that does not tell.
    pub(super) fn set_up_row(&self, section: &Section, id: &str, parts: &mut Vec<(Part, Rect)>, y: &mut i32, dims: (Rect, i32, i32, i32), scale: f64) {
        let Some(of) = section.set_up.as_ref().and_then(|told| told.row(id)) else { return };
        let px = |n: f64| (n * scale).round() as i32;
        let (words, ink, buttons) = says(of);
        let row = set_row(parts, y, "Moonship", dims, scale);
        let button_w = |words: &str| wide(Style::Entry, words, scale) + px(22.);
        let centred = |row: Rect| Rect { y: row.y + (row.height - px(CONTROL)) / 2, height: px(CONTROL), ..row };
        // One button stands at the row's end where the words leave it room;
        // else they stand under them.
        let mut end = row.x + row.width;
        let fits = |room: i32| wide(Style::Quiet, &words, scale) <= room;
        let beside = match buttons.as_slice() {
            [(_, says)] => fits(row.width - button_w(says) - px(10.)),
            _ => false,
        };
        if let Some((set, says)) = buttons.first().filter(|_| beside) {
            let w = button_w(says);
            parts.push((Part::Button(Spot::Set(set.clone()), (*says).to_owned(), Look::Plain), Rect { x: end - w, width: w, ..centred(row) }));
            end -= w + px(10.);
        }
        let room = (end - row.x).max(0);
        for (at, line) in lines_of(&words, Style::Quiet, room, 4, scale).into_iter().enumerate() {
            if at > 0 {
                *y += px(18.);
            }
            parts.push((Part::Words(line, ink, Style::Quiet), Rect { y: row.y + px(18.) * at as i32, width: room, ..row }));
        }
        if of.state == State::Changed {
            let path = the::fit_path(&section.shown(&of.path), Style::Code, row.width, scale);
            parts.push((Part::Words(path, Ink::Tertiary, Style::Code), Rect { y: *y - px(4.), height: px(18.), ..row }));
            *y += px(16.);
        }
        if beside || buttons.is_empty() {
            return;
        }
        let row = Rect { y: *y, ..row };
        *y += px(SET);
        let mut x = row.x;
        for (set, says) in buttons {
            let w = button_w(says).min(row.width);
            parts.push((Part::Button(Spot::Set(set), says.to_owned(), Look::Plain), Rect { x, width: w, ..centred(row) }));
            x += w + px(10.);
        }
    }

    /// Whether Moonship is in agents of the computer shown.
    pub fn has_set_up(&self) -> bool {
        self.section().and_then(|section| section.set_up.as_ref()).is_some_and(|told| told.rows.iter().any(|row| row.state != State::Never))
    }

    /// What the line under the list of a computer says of the agents there
    /// that are not set up: none where all are.
    pub(super) fn not_set_up(&self) -> Option<String> {
        if self.adding.is_some() {
            return None;
        }
        let told = self.section()?.set_up.as_ref()?;
        let n = told.rows.iter().filter(|row| told.misses(row)).count();
        Some(match (n, told.rows.len()) {
            (0, _) => return None,
            (1, 1) => "This agent is not set up for Moonship.".to_owned(),
            (n, all) if n == all => "These agents are not set up for Moonship.".to_owned(),
            (1, _) => "1 of these agents is not set up for Moonship.".to_owned(),
            (n, _) => format!("{n} of these agents are not set up for Moonship."),
        })
    }
}

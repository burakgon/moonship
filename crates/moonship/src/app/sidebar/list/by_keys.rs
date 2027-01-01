//! The list by keyboard: one of its rows, or of what is pressed around them,
//! has the keys and a ring around it. The arrows go from one to the next, Tab
//! also to the buttons in a row, Return does what a press does, and → and ←
//! open and shut a project.
use super::*;
use crate::app::look;

const RETURN: u16 = 0x24;
const ENTER: u16 = 0x4c;
const TAB: u16 = 0x30;
const SPACE: u16 = 0x31;
const ESCAPE: u16 = 0x35;
const HOME: u16 = 0x73;
const PAGE_UP: u16 = 0x74;
const END: u16 = 0x77;
const PAGE_DOWN: u16 = 0x79;
const LEFT_KEY: u16 = 0x7b;
const RIGHT_KEY: u16 = 0x7c;
const DOWN: u16 = 0x7d;
const UP: u16 = 0x7e;

/// The keyboard in the list.
#[derive(Debug, Default)]
pub(in crate::app::sidebar) struct Keyed {
    on: bool,
    /// What has it there, by what it is and not by its place: rows change
    /// theirs. As the keyboard leaves the list it is remembered.
    at: Option<Action>,
    /// How far down all the rows that one was: where it goes, as one marked
    /// as done does, the one that comes to its place has the keys.
    down: i32,
}

/// What can have the keys: where it is, what it is known by, and what of the
/// list it is, where it is no line around that.
pub(super) type Keyable = (Rect, Action, Option<Kind>);

/// What a key in the list came to.
#[derive(Debug, PartialEq)]
pub enum Did {
    /// It went to another row, or there is none.
    Went,
    /// What a press on the row does.
    Press(Action),
    /// The keyboard goes back to what is in front.
    Leaves,
    /// It is no key of the list's.
    Nothing,
}

impl List {
    /// What a row is, whatever stands in it now and wherever it leads.
    fn itself(&self, kind: Kind) -> Option<Action> {
        match kind {
            // The tile of a project opens and shuts it, which its row does.
            Kind::Arrow(..) | Kind::Nothing | Kind::Unread(_) => None,
            Kind::Project(at, first) => self.action(Kind::Arrow(at, first)),
            kind => match self.action(kind)? {
                Action::Open { computer, workspace, .. } => Some(Action::Open { computer, workspace, terminal: None }),
                other => Some(other),
            },
        }
    }
}

/// Whether it is a button in a row and not the row: Tab alone stops at it.
pub(super) fn in_row(kind: Option<Kind>) -> bool {
    matches!(kind, Some(Kind::Add(..) | Kind::Sign(..) | Kind::Quick(..)))
}

impl Bar {
    /// Whether the list is in sight, so that the keyboard can go there.
    pub fn list_in_reach(&self) -> bool {
        self.side() > 0 && !self.list.places.is_empty()
    }

    pub fn list_has_keys(&self) -> bool {
        self.list.keyed.on
    }

    /// Gives the keyboard to the list, to what had it there last or to the
    /// row of what is in front; or takes it from there. Whether that changed
    /// anything.
    pub fn give_list_keys(&mut self, on: bool) -> bool {
        if on && self.keyed().is_none() {
            let front = self.list.places.iter().find(|place| self.in_front(place.kind)).and_then(|place| self.list.itself(place.kind));
            self.list.keyed.at = front.or_else(|| self.keyable().into_iter().find(|(.., kind)| kind.is_some()).map(|(_, action, _)| action));
        }
        let changed = self.list.keyed.on != on;
        self.list.keyed.on = on;
        if on {
            self.keyed_into_sight();
            self.keyed_follows();
        }
        changed
    }

    /// All that can have the keys, from the top: the lines over the rows, all
    /// the rows, those too that are scrolled away, and the lines under them.
    pub(super) fn keyable(&self) -> Vec<Keyable> {
        let from_top = |(rect, ..): &Keyable| (rect.y, rect.x);
        let around = self.fixed().into_iter().filter(|(_, action)| *action != Action::BlocksPresses).map(|(rect, action)| (rect, action, None));
        let (mut all, mut under): (Vec<_>, Vec<_>) = around.partition(|(rect, ..)| rect.y < self.list_top());
        let mut rows: Vec<_> = self.list.places.iter().filter_map(|place| Some((place.rect, self.list.itself(place.kind)?, Some(place.kind)))).collect();
        for part in [&mut all, &mut rows, &mut under] {
            part.sort_by_key(from_top);
        }
        all.extend(rows);
        all.extend(under);
        all
    }

    pub(super) fn keyed(&self) -> Option<Keyable> {
        let at = self.list.keyed.at.as_ref()?;
        self.keyable().into_iter().find(|(_, action, _)| action == at)
    }

    /// What of the list has the keys, which is drawn as what is under the
    /// pointer is: with its buttons.
    pub(super) fn keyed_kind(&self) -> Option<Kind> {
        self.list.keyed.on.then(|| self.keyed())??.2
    }

    /// The rows were laid out anew: what has the keys is where it is now, and
    /// where it is gone, the row that came to its place has them.
    pub(super) fn keyed_follows(&mut self) {
        if !self.list.keyed.on {
            return;
        }
        let scrolled = self.list.scroll.round() as i32;
        if let Some((rect, _, kind)) = self.keyed() {
            if kind.is_some() {
                self.list.keyed.down = rect.y + scrolled;
            }
            return;
        }
        let down = self.list.keyed.down;
        let next = self.keyable().into_iter().filter(|(.., kind)| kind.is_some() && !in_row(*kind)).min_by_key(|(rect, ..)| (rect.y + scrolled - down).abs());
        self.list.keyed.at = next.map(|(_, action, _)| action);
    }

    /// A key pressed while the list has the keyboard.
    pub fn list_key(&mut self, code: u16, shift: bool) -> Did {
        let all = self.keyable();
        if all.is_empty() && code != ESCAPE {
            return Did::Nothing;
        }
        let at = self.list.keyed.at.as_ref().and_then(|at| all.iter().position(|(_, action, _)| action == at));
        let kind = at.and_then(|at| all[at].2);
        let last = all.len().saturating_sub(1);
        let whole = |n: &usize| !in_row(all[*n].2);
        // The row that a button is in, or the row itself; and as many rows on
        // or back from there, over the buttons in them.
        let own = |at: usize| (0..=at).rev().find(whole).unwrap_or(at);
        let rows = |at: usize, by: usize, back: bool| {
            let from = own(at);
            let found = if back { (0..from).rev().filter(whole).take(by).last() } else { (from + 1..all.len()).filter(whole).take(by).last() };
            found.unwrap_or(from)
        };
        let page = (f64::from(self.list_bottom() - self.list_top()) / f64::from(self.px(30.).max(1))).max(1.) as usize;
        let to = match (code, at) {
            (ESCAPE, _) => return Did::Leaves,
            (RETURN | ENTER | SPACE, Some(at)) => {
                let (_, action, kind) = &all[at];
                // What it leads to now, and not what it is known by.
                return Did::Press(kind.and_then(|kind| self.list.action(kind)).unwrap_or_else(|| action.clone()));
            }
            (RIGHT_KEY | LEFT_KEY, Some(at)) => match kind {
                Some(Kind::Project(..)) => match self.keyed_open(&all[at].1) {
                    Some(open) if open == (code == LEFT_KEY) => return Did::Press(all[at].1.clone()),
                    // Into one that stands open.
                    Some(true) => rows(at, 1, false),
                    _ => at,
                },
                Some(_) if code == LEFT_KEY && in_row(kind) => own(at),
                // From a row to the project it is in.
                Some(_) if code == LEFT_KEY => all[..at].iter().rposition(|(.., kind)| matches!(kind, Some(Kind::Project(..)))).unwrap_or(at),
                _ => at,
            },
            (_, None) if matches!(code, UP | DOWN | TAB | PAGE_UP | PAGE_DOWN | HOME | END) => all.iter().position(|(.., kind)| kind.is_some()).unwrap_or(0),
            (UP | DOWN, Some(at)) => rows(at, 1, code == UP),
            (TAB, Some(at)) if shift => at.saturating_sub(1),
            (TAB, Some(at)) => at + 1,
            (HOME, _) => 0,
            (END, _) => own(last),
            (PAGE_UP | PAGE_DOWN, Some(at)) => rows(at, page, code == PAGE_UP),
            _ => return Did::Nothing,
        };
        if let Some((_, action, _)) = all.into_iter().nth(to.min(last)) {
            self.list.keyed.at = Some(action);
        }
        self.keyed_into_sight();
        self.keyed_follows();
        Did::Went
    }

    /// Whether the drawer stands open that this opens and shuts.
    fn keyed_open(&self, fold: &Action) -> Option<bool> {
        let Action::Fold { computer, project } = fold else { return None };
        self.drawer_open(computer, project)
    }

    /// Scrolls the list as far as it must for its row to be seen whole.
    fn keyed_into_sight(&mut self) {
        let Some((rect, _, Some(_))) = self.keyed() else { return };
        let (top, bottom, fade) = (self.list_top(), self.list_bottom(), self.fade());
        let by = if rect.y < top + fade { rect.y - top - fade } else { (rect.y + rect.height + fade - bottom).max(0) };
        if by != 0 {
            self.list.scroll = crate::between(self.list.scroll + f64::from(by), 0., self.list.most);
            self.lay_out_list();
        }
    }

    /// The ring around what has the keys: inside a row, as that is as wide as
    /// the list, and around a button.
    pub(super) fn keyed_marks(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        if !self.list.keyed.on {
            return;
        }
        let Some((r, _, kind)) = self.keyed() else { return };
        // Of a row that goes under an edge of the list, what is seen.
        let (top, bottom) = if kind.is_some() { (self.list_top().max(r.y), self.list_bottom().min(r.y + r.height)) } else { (r.y, r.y + r.height) };
        let by = if in_row(kind) { 0 } else { self.px(2.) };
        let inner = Rect { x: r.x + by, y: top + by, width: r.width - 2 * by, height: bottom - top - 2 * by };
        if inner.height > 0 && inner.width > 0 {
            look::ring(&mut Paint { marks, scale: self.scale }, inner, 6., theme);
        }
    }

    /// What has the keys in the list, for the control channel.
    pub(super) fn describe_keyed(&self, out: &mut String) {
        if let Some((rect, action, _)) = self.keyed().filter(|_| self.list.keyed.on) {
            let _ = writeln!(out, "list-keys {rect} {action:?}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{agent, listing, long_list, shown, wrote};
    use super::*;

    /// Two projects that stand open: orbit with two conversations and a branch
    /// with one of its own, and notes with one.
    fn list() -> Bar {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2]), ("orbit", "/ws/flaky", "Flaky test", "ms/flaky-test", &[5]), ("notes", "", "notes", "main", &[7])]);
        [1, 2, 5, 7].into_iter().for_each(|id| agent(&mut bar, id, "idle", ""));
        wrote(&mut bar, &[(1, 60), (2, 120), (5, 180), (7, 600)]);
        shown(&mut bar);
        bar
    }

    /// The same with the keyboard, in the row of `id`, which is in front.
    fn list_at(id: u32) -> Bar {
        let mut bar = list();
        bar.look_at(id);
        shown(&mut bar);
        assert!(bar.give_list_keys(true));
        assert_eq!(bar.list_key(RETURN, false), Did::Press(goes_to(id)));
        bar
    }

    fn goes_to(terminal: u32) -> Action {
        Action::Agent { computer: "local".into(), terminal }
    }

    fn fold(project: &str) -> Action {
        Action::Fold { computer: "local".into(), project: format!("/code/{project}") }
    }

    #[test]
    fn the_arrows_lead_to_every_line_and_row_and_return_does_what_a_press_does_there() {
        let mut bar = list();
        // What the pointer does in the middle of each, from the top.
        let rows = bar.list.places.iter().filter(|place| !in_row(Some(place.kind)) && !matches!(place.kind, Kind::Arrow(..) | Kind::Nothing)).map(|place| place.rect);
        let mut all: Vec<Rect> = bar.fixed().into_iter().map(|(rect, _)| rect).chain(rows).collect();
        all.sort_by_key(|rect| (rect.y, rect.x));
        let all: Vec<Action> = all.iter().map(|r| bar.list_action_at(f64::from(r.x + r.width / 2), f64::from(r.y + r.height / 2)).unwrap()).collect();
        // Two projects, four conversations, New Work, Search, Settings and
        // more.
        assert!(all.len() >= 10 && all.contains(&goes_to(7)) && all.contains(&Action::New), "{all:?}");

        assert!(!bar.list_has_keys() && bar.give_list_keys(true) && bar.list_has_keys());
        assert_eq!(bar.list_key(HOME, false), Did::Went);
        for (k, does) in all.iter().enumerate() {
            assert_eq!([RETURN, SPACE].map(|key| bar.list_key(key, false)), [does, does].map(|does| Did::Press(does.clone())), "{k}");
            assert_eq!(bar.list_key(DOWN, false), Did::Went);
        }
        // At the last it stays, and so it does at the first.
        for does in all.iter().rev() {
            assert_eq!(bar.list_key(RETURN, false), Did::Press(does.clone()));
            bar.list_key(UP, false);
        }
        assert_eq!(bar.list_key(RETURN, false), Did::Press(all[0].clone()));
        bar.list_key(END, false);
        assert_eq!(bar.list_key(ENTER, false), Did::Press(all[all.len() - 1].clone()));
    }

    #[test]
    fn tab_stops_at_the_buttons_in_a_row_too_and_they_stand_there_as_under_the_pointer() {
        let mut bar = list_at(1);
        let theme = Theme::named("dark").unwrap();
        let buttons = |bar: &Bar| {
            let row = bar.list.places.iter().find(|place| bar.list.action(place.kind) == Some(goes_to(1))).unwrap().rect;
            let mut marks = vec![];
            bar.list_marks(&theme, &mut marks);
            let drawn = |button: Icon| marks.iter().any(|mark| matches!(mark, Mark::Icon { icon, y, .. } if *icon == button && (row.y..row.y + row.height).contains(y)));
            [Icon::Clock, Icon::Check].map(drawn)
        };
        assert_eq!(buttons(&bar), [true, true]);
        let (computer, row) = (|| "local".to_owned(), || Row::Terminal(1));
        for (key, shift, comes) in [
            (TAB, false, Action::Snooze { computer: computer(), row: row() }),
            (TAB, false, Action::Done { computer: computer(), row: row() }),
            (TAB, true, Action::Snooze { computer: computer(), row: row() }),
            // Back to its row, and over them to the next.
            (LEFT_KEY, false, goes_to(1)),
            (TAB, false, Action::Snooze { computer: computer(), row: row() }),
            (DOWN, false, goes_to(2)),
        ] {
            assert_eq!(bar.list_key(key, shift), Did::Went);
            assert_eq!(bar.list_key(RETURN, false), Did::Press(comes));
        }
        // They go with the keyboard.
        assert_eq!(buttons(&bar), [false, false]);
    }

    #[test]
    fn left_and_right_lead_out_of_a_project_and_shut_it_and_open_it_and_lead_into_it() {
        let mut bar = list_at(2);
        let turns = |bar: &mut Bar| {
            bar.turn_drawer("local", "/code/orbit");
            shown(bar);
        };
        assert_eq!(bar.list_key(LEFT_KEY, false), Did::Went);
        assert_eq!(bar.list.keyed.at, Some(fold("orbit")));
        assert_eq!(bar.list_key(LEFT_KEY, false), Did::Press(fold("orbit")));
        turns(&mut bar);
        // Shut it stays where it is, and → opens it.
        assert_eq!((bar.list_key(LEFT_KEY, false), bar.list.keyed.at.clone()), (Did::Went, Some(fold("orbit"))));
        assert_eq!(bar.list_key(RIGHT_KEY, false), Did::Press(fold("orbit")));
        turns(&mut bar);
        assert_eq!((bar.list_key(RIGHT_KEY, false), bar.list.keyed.at.clone()), (Did::Went, Some(goes_to(1))));
    }

    /// As one that was marked as done, or a conversation that was ended: one
    /// goes on from there with the next.
    #[test]
    fn a_row_that_goes_leaves_the_keyboard_to_the_one_that_comes_to_its_place() {
        let mut bar = list_at(2);
        bar.facts.insert(2, Facts { id: 2, program: "zsh".into(), ..Facts::default() });
        shown(&mut bar);
        let flaky = |terminal: Option<u32>| Action::Open { computer: "local".into(), workspace: "id-Flaky test".into(), terminal };
        assert_eq!(bar.list.keyed.at, Some(flaky(None)));
        // It is known by what it is, and pressed it leads where it leads now.
        assert_eq!(bar.list_key(RETURN, false), Did::Press(flaky(Some(5))));
    }

    #[test]
    fn what_has_the_keyboard_comes_into_sight_clear_of_where_the_list_fades_out() {
        let mut bar = long_list();
        shown(&mut bar);
        assert!(bar.list.most > 1000. && bar.give_list_keys(true));
        // Whether a row has it, and that is seen whole.
        let row = |bar: &Bar| {
            let (rect, _, kind) = bar.keyed().unwrap();
            let (above, below) = bar.list.goes_on();
            let clear = |goes_on: bool| if goes_on { bar.fade() } else { 0 };
            let seen = rect.y >= bar.list_top() + clear(above) && rect.y + rect.height <= bar.list_bottom() - clear(below);
            assert!(kind.is_none() || seen, "{rect:?}");
            kind.is_some()
        };
        // Over the list, and from there to its first row.
        bar.list_key(HOME, false);
        while !row(&bar) {
            assert_eq!(bar.list_key(DOWN, false), Did::Went);
        }
        assert_eq!(bar.list.scroll, 0.);
        let mut pages = 0;
        while row(&bar) {
            assert_eq!(bar.list_key(PAGE_DOWN, false), Did::Went);
            pages += 1;
            assert!(pages < 10);
        }
        assert!(pages > 2 && bar.list.scroll > 1000., "{pages}");
        bar.list_key(PAGE_UP, false);
        assert!(row(&bar));
    }

    #[test]
    fn the_list_remembers_what_had_the_keyboard_and_takes_no_key_that_is_not_its_own() {
        let mut bar = list_at(7);
        bar.list_key(UP, false);
        assert_eq!(bar.list.keyed.at, Some(fold("notes")));
        assert!(bar.describe().contains("list-keys "));
        assert_eq!([0x00, ESCAPE].map(|key| bar.list_key(key, false)), [Did::Nothing, Did::Leaves]);
        assert!(bar.give_list_keys(false) && !bar.give_list_keys(false));
        assert!(!bar.describe().contains("list-keys ") && bar.keyed_kind().is_none());
        assert!(bar.give_list_keys(true));
        assert_eq!(bar.list.keyed.at, Some(fold("notes")));
        // What is gone meanwhile leaves it to what is in front.
        bar.give_list_keys(false);
        bar.list.keyed.at = Some(goes_to(9));
        bar.give_list_keys(true);
        assert_eq!(bar.list.keyed.at, Some(goes_to(7)));
    }
}

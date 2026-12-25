//! The line about Moonship on the other computers, over the one that tells
//! of this computer's own: how many have an older one, which a press on it
//! updates, then how that goes. Its × puts it away.
use super::super::{
    card::{Paint, tint},
    computers::Others,
    glyphs::Style,
    icons::Icon,
    renderer::Align,
    theme::{Theme, scale},
};
use super::*;

/// The line, and the air under it, as the other's.
const HIGH: f64 = 34.;
const STEP: f64 = 38.;

impl Bar {
    /// What the line says, where it is: not in a window too low for its
    /// list, and never in one of its own, which nobody tells of the others.
    pub fn others(&self) -> Option<&Others> {
        self.others.as_ref().filter(|_| self.size.1 as f64 >= 330. * self.scale)
    }

    /// Whether the person sees the line.
    pub fn shows_others(&self) -> bool {
        self.listed() && self.others().is_some()
    }

    /// Takes what is to be said of the others now: whether that changes what
    /// shows. It comes and goes over the end of the list, and waits with
    /// that while the pointer is on the list, where a press may be on its
    /// way to a row.
    pub fn tell_others(&mut self, others: Option<Others>) -> bool {
        let on_list = self.pointer.is_some_and(|(x, y)| self.owns(x) && (f64::from(self.list_top())..f64::from(self.fixed_top())).contains(&y));
        if self.others == others || on_list && self.others.is_some() != others.is_some() {
            return false;
        }
        self.others = others;
        self.lay_out(self.size, self.scale);
        true
    }

    /// The room it takes of the list, in pixels.
    pub(super) fn others_room(&self) -> i32 {
        if self.others().is_some() { self.px(STEP) } else { 0 }
    }

    /// Where it is pressed, and its × where it can be put away.
    pub(super) fn others_fixed(&self) -> Vec<(Rect, Action)> {
        let Some(others) = self.others() else { return Vec::new() };
        let under = if self.notice().is_some() { self.px(STEP) } else { 0 };
        let line = Rect { x: self.px(10.), y: self.fixed_top() - under - self.px(STEP), width: self.side() - self.px(20.), height: self.px(HIGH) };
        let side = self.px(26.);
        let away = Rect { x: line.x + line.width - self.px(4.) - side, y: line.y + (line.height - side) / 2, width: side, height: side };
        let mut fixed = vec![(line, Action::Others)];
        if matches!(others, Others::Behind(_) | Others::Refused(_)) {
            fixed.push((away, Action::OthersAway));
        }
        fixed
    }

    pub(super) fn others_tip(&self, action: &Action) -> Option<String> {
        match action {
            Action::Others => self.others().map(Others::tip),
            Action::OthersAway => Some("Put this away until the next version".to_owned()),
            _ => None,
        }
    }

    /// Draws a part of it: whether it was one.
    pub(super) fn others_marks(&self, r: Rect, action: &Action, over: bool, theme: &Theme, p: &mut Paint<'_, '_>) -> bool {
        let c = &theme.chrome;
        match action {
            Action::Others => {}
            Action::OthersAway => {
                if over {
                    p.fill(r, scale::CONTROL, theme.over());
                }
                p.sized(r, Icon::Close, 12., if over { c.label } else { c.secondary });
                return true;
            }
            _ => return false,
        }
        let Some(others) = self.others() else { return true };
        let (icon, ink) = match others {
            Others::Behind(_) => (Icon::Monitor, theme.accent()),
            Others::Going(..) => (Icon::Spinner(self.spin), theme.accent()),
            Others::Updated(_) => (Icon::Check, theme.accent()),
            Others::Refused(_) => (Icon::Problem, c.status[4]),
        };
        p.fill(r, 9., tint(ink, if over { 0x38 } else { 0x22 }));
        p.icon(Rect { x: r.x + p.px(10.), width: p.px(16.), ..r }, icon, ink);
        let end = self.others_fixed().iter().find(|(_, action)| *action == Action::OthersAway).map_or(r.x + r.width - p.px(10.), |(away, _)| away.x - p.px(4.));
        let x = r.x + p.px(36.);
        let room = Rect { x, width: (end - x).max(0), ..r };
        let words = others.fitting(|words| (Style::Title.wide(words) * p.scale).ceil() as i32 <= room.width);
        p.text(room, &words, Style::Title, Align::Start, c.label);
        true
    }

    /// The name and the words of a part of it, for the window's tests.
    pub(super) fn others_said(&self, action: &Action) -> Option<(&'static str, String)> {
        match action {
            Action::Others => Some(("others", self.others()?.words()[0].clone())),
            Action::OthersAway => Some(("others-away", String::new())),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(of: &[&str]) -> Vec<String> {
        of.iter().map(|name| name.to_string()).collect()
    }

    fn at(bar: &Bar, wanted: &Action) -> Option<Rect> {
        bar.fixed().into_iter().find(|(_, action)| action == wanted).map(|(r, _)| r)
    }

    #[test]
    fn the_line_about_the_others_has_a_place_of_its_own_over_the_one_about_this_computer() {
        let mut bar = Bar::new(Default::default());
        bar.list.unread = true;
        bar.lay_out((1280, 800), 1.);
        let (news, bottom) = (at(&bar, &Action::Notice).unwrap(), bar.list_bottom());
        assert!(bar.tell_others(Some(Others::Behind(names(&["studio", "box"])))));
        let line = at(&bar, &Action::Others).unwrap();
        // What stood there stays where it was: a press on its way to it is
        // no update.
        assert_eq!(at(&bar, &Action::Notice), Some(news));
        assert!(line.y + line.height <= news.y && bar.list_bottom() <= line.y && bar.list_bottom() < bottom, "{line:?} {news:?}");
        let away = at(&bar, &Action::OthersAway).unwrap();
        assert!(line.contains(f64::from(away.x), f64::from(away.y)) && line.contains(f64::from(away.x + away.width - 1), f64::from(away.y + away.height - 1)));
        let middle = |r: Rect| (f64::from(r.x + r.width / 2), f64::from(r.y + r.height / 2));
        let (x, y) = middle(away);
        assert_eq!(bar.list_action_at(x, y), Some(Action::OthersAway));
        assert_eq!(bar.list_action_at(f64::from(line.x + 40), y), Some(Action::Others));
        // While they are updated there is nothing to put away.
        assert!(bar.tell_others(Some(Others::Going(0, names(&["studio", "box"])))));
        assert_eq!(at(&bar, &Action::OthersAway), None);
        // A window of its own, and one too low for its list, have none.
        bar.lay_out((1280, 300), 1.);
        assert_eq!((at(&bar, &Action::Others), bar.others_room()), (None, 0));
    }

    #[test]
    fn it_neither_comes_nor_goes_under_a_pointer_on_the_list() {
        let mut bar = Bar::new(Default::default());
        bar.lay_out((1280, 800), 1.);
        let behind = Some(Others::Behind(names(&["studio"])));
        bar.pointer = Some((40., f64::from(bar.list_bottom() - 10)));
        assert!(!bar.tell_others(behind.clone()) && bar.others().is_none());
        // Beside the list, or on what stays under it, it does.
        bar.pointer = Some((900., 400.));
        assert!(bar.tell_others(behind));
        bar.pointer = Some((40., f64::from(bar.list_bottom() - 10)));
        // What it says changes in its place.
        assert!(bar.tell_others(Some(Others::Updated(names(&["studio"])))));
        assert!(!bar.tell_others(None) && bar.others().is_some());
        bar.pointer = None;
        assert!(bar.tell_others(None) && bar.others().is_none());
    }
}

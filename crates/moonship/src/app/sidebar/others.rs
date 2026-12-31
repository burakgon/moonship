//! The line about Moonship on the other computers, over the one that tells
//! of this computer's own: how many have an older one, which a press on it
//! updates, then how that goes. And where that has nothing to tell, the
//! computers whose agents do not know Moonship yet. Before all that it offers
//! to go on with the conversations that were cut off as every program ended,
//! and says under it what cut them off. Its × puts it away.
use super::super::{
    card::{Paint, tint},
    computers::Others,
    glyphs::Style,
    icons::Icon,
    renderer::Align,
    theme::{Theme, scale},
};
use super::*;

/// The line, one that says why under its words, and the air under it, as the
/// other's.
const HIGH: f64 = 34.;
const TALL: f64 = 46.;
const AIR: f64 = 4.;

/// The room it takes of the list, with that air.
fn takes(others: Option<&Others>) -> f64 {
    others.map_or(0., |others| if others.why().is_some() { TALL } else { HIGH } + AIR)
}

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
    /// shows. It comes, goes and is another height over the end of the list,
    /// and waits with that while the pointer is on the list, where a press may
    /// be on its way to a row.
    pub fn tell_others(&mut self, others: Option<Others>) -> bool {
        let on_list = self.pointer.is_some_and(|(x, y)| self.owns(x) && (f64::from(self.list_top())..f64::from(self.fixed_top())).contains(&y));
        if self.others == others || on_list && takes(self.others.as_ref()) != takes(others.as_ref()) {
            return false;
        }
        self.others = others;
        self.lay_out(self.size, self.scale);
        true
    }

    /// The room it takes of the list, in pixels.
    pub(super) fn others_room(&self) -> i32 {
        self.px(takes(self.others()))
    }

    /// Where it is pressed, and its × where it can be put away.
    pub(super) fn others_fixed(&self) -> Vec<(Rect, Action)> {
        let Some(others) = self.others() else { return Vec::new() };
        let (under, step) = (if self.notice().is_some() { self.px(HIGH + AIR) } else { 0 }, self.others_room());
        let line = Rect { x: self.px(10.), y: self.fixed_top() - under - step, width: self.side() - self.px(20.), height: step - self.px(AIR) };
        let side = self.px(26.);
        let away = Rect { x: line.x + line.width - self.px(2.) - side, y: line.y + (line.height - side) / 2, width: side, height: side };
        let mut fixed = vec![(line, Action::Others)];
        if matches!(others, Others::Behind(_) | Others::Refused(_) | Others::Lack(_) | Others::Cut(_)) {
            fixed.push((away, Action::OthersAway));
        }
        fixed
    }

    pub(super) fn others_tip(&self, action: &Action) -> Option<String> {
        match action {
            Action::Others => self.others().map(Others::tip),
            Action::OthersAway if matches!(self.others(), Some(Others::Lack(_))) => Some("Do not ask again. Settings › Agents still offers it.".to_owned()),
            Action::OthersAway if matches!(self.others(), Some(Others::Cut(_))) => Some("Leave them as they are. Each still has its own Continue.".to_owned()),
            Action::OthersAway => Some("Put this away until the next version".to_owned()),
            _ => None,
        }
    }

    /// Its words as they are drawn, each line of them with its style and its
    /// place in the line at `r`. Half a point smaller they still say how many
    /// computers it is about, before that goes.
    fn others_words(&self, others: &Others, r: Rect) -> Vec<(String, Style, Rect)> {
        // Up to the × itself, whose button is larger than it is.
        let end = self.others_fixed().iter().find(|(_, action)| *action == Action::OthersAway).map_or(r.x + r.width - self.px(10.), |(away, _)| away.x + self.px(2.));
        let x = r.x + self.px(36.);
        let room = Rect { x, width: (end - x).max(0), ..r };
        let fits = |words: &str, style: Style| (style.wide(words) * self.scale).ceil() as i32 <= room.width;
        let whole = &others.words()[0];
        let style = if !fits(whole, Style::Title) && fits(whole, Style::Tab) { Style::Tab } else { Style::Title };
        let words = others.fitting(|words| fits(words, style));
        let Some(why) = others.why_fitting(|words| fits(words, Style::Note)) else { return vec![(words, style, room)] };
        let line = |y: f64, height: f64| Rect { y: r.y + self.px(y), height: self.px(height), ..room };
        vec![(words, style, line(6., 18.)), (why, Style::Note, line(24., 15.))]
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
            Others::Lack(_) => (Icon::Agent, theme.accent()),
            Others::Cut(_) => (Icon::Play, theme.accent()),
            Others::Carrying(..) => (Icon::Spinner(self.spin), theme.accent()),
            Others::WentOn(_) => (Icon::Check, theme.accent()),
        };
        p.fill(r, 9., tint(ink, if over { 0x38 } else { 0x22 }));
        p.icon(Rect { x: r.x + p.px(10.), width: p.px(16.), ..r }, icon, ink);
        for ((words, style, room), ink) in self.others_words(others, r).into_iter().zip([c.label, c.secondary]) {
            p.text(room, &words, style, Align::Start, ink);
        }
        true
    }

    /// The name and the words of a part of it, for the window's tests.
    pub(super) fn others_said(&self, action: &Action) -> Option<(&'static str, String)> {
        match action {
            Action::Others => {
                let others = self.others()?;
                Some(("others", others.words().into_iter().take(1).chain(others.why().map(|[why, _]| why)).collect::<Vec<_>>().join(" | ")))
            }
            Action::OthersAway => Some(("others-away", String::new())),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::computers::Chat;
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
    fn how_many_computers_lack_it_is_said_in_a_list_as_wide_as_it_is_at_first() {
        let mut bar = Bar::new(Default::default());
        bar.lay_out((1280, 800), 1.);
        assert!(bar.tell_others(Some(Others::Lack(names(&["local", "studio", "box"])))));
        let words = |bar: &Bar| bar.others_words(bar.others().unwrap(), at(bar, &Action::Others).unwrap()).remove(0);
        // What the letters of another system are wide is not known here.
        if cfg!(target_os = "macos") {
            assert_eq!(words(&bar).0, "Set Up Agents on 3 Computers");
        }
        for width in [size::WIDTH, size::LEAST_WIDTH] {
            bar.set_width(width);
            let (says, style, room) = words(&bar);
            assert!(style.wide(&says).ceil() as i32 <= room.width, "{says} in {room:?}");
            // Never under the ×, which is 12 points wide in its button.
            let away = at(&bar, &Action::OthersAway).unwrap();
            assert!(room.x + room.width <= away.x + (away.width - 12) / 2);
        }
        assert_eq!(words(&bar).0, "Set Up Agents");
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

    #[test]
    fn what_cut_the_conversations_off_stands_under_what_goes_on_with_them() {
        let mut bar = Bar::new(Default::default());
        bar.list.unread = true;
        bar.lay_out((1280, 800), 1.);
        assert!(bar.tell_others(Some(Others::Behind(names(&["studio"])))));
        let (news, low, bottom) = (at(&bar, &Action::Notice).unwrap(), at(&bar, &Action::Others).unwrap(), bar.list_bottom());
        let one = vec![Chat { name: "Mend the parser".into(), computer: "northern-pc".into() }];
        assert!(bar.tell_others(Some(Others::Cut(one.clone()))));
        let line = at(&bar, &Action::Others).unwrap();
        assert_eq!((at(&bar, &Action::Notice), line.y + line.height), (Some(news), low.y + low.height));
        assert!(line.height > low.height && bar.list_bottom() == bottom - (line.height - low.height), "{line:?} {low:?}");
        for (width, why) in [(size::WIDTH, "Cut off by a restart on northern-pc"), (size::LEAST_WIDTH, "northern-pc restarted")] {
            bar.set_width(width);
            let (line, away) = (at(&bar, &Action::Others).unwrap(), at(&bar, &Action::OthersAway).unwrap());
            let words = bar.others_words(bar.others().unwrap(), line);
            let [(says, style, over), (under, note, below)] = words.as_slice() else { panic!("{words:?}") };
            assert!(says.starts_with("Continue “Mend"), "{says}");
            // What the letters of another system are wide is not known here.
            if cfg!(target_os = "macos") {
                assert_eq!(under, why);
            }
            for (says, style, room) in [(says, style, over), (under, note, below)] {
                assert!(style.wide(says).ceil() as i32 <= room.width && room.x + room.width <= away.x + (away.width - 12) / 2, "{says} in {room:?}");
            }
            assert!(line.y < over.y && over.y + over.height <= below.y && below.y + below.height < line.y + line.height, "{words:?} in {line:?}");
        }
        // It is as high until all went on, and nothing jumps under the pointer.
        bar.set_width(size::WIDTH);
        for others in [Others::Carrying(0, one.clone()), Others::WentOn(one)] {
            assert!(bar.tell_others(Some(others)));
            assert_eq!(at(&bar, &Action::Others), Some(line));
        }
        bar.pointer = Some((40., f64::from(bar.list_bottom() - 10)));
        assert!(!bar.tell_others(Some(Others::Behind(names(&["studio"])))));
        bar.pointer = None;
        assert!(bar.tell_others(Some(Others::Behind(names(&["studio"])))));
        assert_eq!(at(&bar, &Action::Others), Some(low));
    }
}

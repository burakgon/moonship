//! The sign of talking that goes on into what is not in sight: whose it is, a
//! press on which goes there, the level, and the microphone, which stops it.
//! It stands in the strip over the Main area, between the tabs and the
//! controls; where a page or Settings lies over that, or the list or the panel
//! of a narrow window, at the window's bottom right, where it says things.
use super::*;
use crate::app::voice::{self as talking, Sign, Target, fields::Hears};

/// The most room it takes at the window's bottom right, in points.
const MOST: f64 = 340.;

impl Viewer {
    /// Whether what is talked into is on the screen as it is drawn now, with
    /// the level. A card over it does not count: it is seen beside that, and
    /// is there again in a moment.
    fn said_in_sight(&self, target: &Target) -> bool {
        let Some(bar) = &self.bar else { return true };
        // The form of a pull request is a card itself.
        if let (Target::Field(_, named), Some(form)) = (target, &self.pull_request)
            && form.named() == *named
        {
            return self.screen.is_none();
        }
        if self.screen.is_some() || self.middle_open() {
            return false;
        }
        let bare = self.writes() || !bar.file_replaces_terminal();
        match target {
            Target::Terminal(route, id) => {
                let carded = self.card_in_front() || self.desk.page.is_some() || self.usage_popover.is_some();
                bare && (talking::seen() || carded) && route.same(&self.connection) && bar.panes().iter().any(|shown| shown.id == *id)
            }
            Target::Chat(..) | Target::Find(..) => bare && talking::seen(),
            Target::NewWork(_) | Target::Field(..) => talking::seen(),
            Target::Test => true,
        }
    }

    /// What the sign says, while there is one.
    fn said_sign(&self) -> Option<Sign> {
        let target = self.voice.tells_of(Instant::now()).filter(|target| !self.said_in_sight(target))?;
        let (named, leads) = match target {
            Target::Chat(route, id) | Target::Terminal(route, id) | Target::Find(route, id) => {
                let bar = self.bar_at(route)?;
                (bar.terminal_title(*id).into_owned(), bar.ids().contains(id))
            }
            Target::NewWork(draft) => ("New Work".to_owned(), self.starting.left_for(*draft).is_some()),
            Target::Field(_, named) => ((*named).to_owned(), false),
            Target::Test => return None,
        };
        Some(Sign { named, leads, floats: self.sign_strip().is_none() })
    }

    /// Its room in the strip, where that is in sight and has some. In the
    /// frame it comes in, the tabs have yet to make it.
    pub(super) fn sign_strip(&self) -> Option<Rect> {
        let bar = self.bar.as_ref().filter(|_| self.screen.is_none() && !self.middle_open())?;
        bar.strip_free().filter(|room| !bar.talked_elsewhere() || f64::from(room.width) >= (talking::SIGN * self.glyphs.scale).floor())
    }

    /// Draws it in the strip, under every card.
    pub(super) fn draw_said_sign(&self, over: &mut Vec<Mark<'_>>) {
        if let (Some(sign), Some(room), Some(bar)) = (self.said_sign(), self.sign_strip(), &self.bar) {
            talking::sign(&mut crate::app::card::Paint { marks: over, scale: self.glyphs.scale }, &self.theme, room, bar.main_area(), sign);
        }
    }

    /// Draws it at the window's bottom right, over what covers the strip.
    pub(super) fn draw_said_sign_over(&self, over: &mut Vec<Mark<'_>>) {
        let Some(sign) = self.said_sign().filter(|sign| sign.floats) else { return };
        let (w, h) = (self.size.0 as i32, self.size.1 as i32);
        over.push(Mark::Clip(None));
        let room = self.sign_foot(MOST);
        talking::sign(&mut crate::app::card::Paint { marks: over, scale: self.glyphs.scale }, &self.theme, room, Rect { x: 0, y: 0, width: w, height: h }, sign);
    }

    /// The room of a sign at the window's bottom right, `most` points wide.
    pub(super) fn sign_foot(&self, most: f64) -> Rect {
        let px = |n: f64| (n * self.glyphs.scale).round() as i32;
        let (w, h) = (self.size.0 as i32, self.size.1 as i32);
        let (high, wide) = (px(34.), px(most).min(w - px(32.)));
        let foot = self.bar.as_ref().map_or(h, |bar| bar.above()) - px(16.);
        Rect { x: w - px(16.) - wide, y: foot - high, width: wide, height: high }
    }

    /// Whether talking has its sign now: what is read aloud has none beside
    /// it.
    pub(super) fn said_sign_shows(&self) -> bool {
        self.said_sign().is_some()
    }

    /// The strip keeps its room while there is a sign, from the next frame on.
    pub(super) fn sign_drawn(&mut self, view: View) {
        let shown = self.said_sign_shows() || self.read_sign_shows();
        if self.bar.as_mut().is_some_and(|bar| bar.talks_elsewhere(shown)) {
            view.request_frame();
        }
    }

    /// Where it ends at the window's bottom right, which what else is said
    /// there stands over.
    pub(super) fn over_said_sign(&self, foot: i32) -> i32 {
        match talking::sign_at() {
            Some((r, true)) => foot.min(r.y - (8. * self.glyphs.scale).round() as i32),
            _ => foot,
        }
    }

    /// Whether a press there is for what lies over it: a card over the
    /// strip, a question over all.
    pub(super) fn said_sign_has(&self, x: f64, y: f64) -> Option<bool> {
        let (_, floats) = talking::sign_at().filter(|(r, _)| r.contains(x, y))?;
        Some(if floats { self.confirmation.is_none() } else { !self.card_in_front() && self.desk.page.is_none() })
    }

    /// What the pointer's tip says of the way there: the whole name, which
    /// has not always room.
    pub(super) fn sign_tip(&self) -> Option<String> {
        Some(format!("Go to {}", self.said_sign()?.named))
    }

    /// To what is talked into, as a press on its notification goes: whatever
    /// is in front makes room for it.
    pub(super) fn voice_there(&mut self, view: View) {
        let Some(target) = self.voice.tells_of(Instant::now()).cloned() else { return };
        match &target {
            Target::Chat(route, id) | Target::Terminal(route, id) | Target::Find(route, id) => {
                self.clear_front(view);
                self.visit_terminal(view, route, *id);
                // The field is the chat's, where the Terminal shows in its
                // place.
                let hidden = self.bar.as_ref().is_some_and(|bar| bar.chat_of(*id).is_none() && self.talks.shows(&self.connection, bar, *id) == Some(false));
                if matches!(target, Target::Chat(..)) && self.connection.same(route) && hidden {
                    self.show_form(view, *id, true);
                }
            }
            Target::NewWork(draft) => {
                if let Some(aim) = self.starting.left_for(*draft).cloned() {
                    self.clear_front(view);
                    self.compose_for_aim(view, aim);
                }
            }
            Target::Field(..) | Target::Test => {}
        }
        view.request_frame();
    }
}

//! The button that says which profile of the browser its page in sight is in,
//! at the right of its head. It has the profile's colour with its first letter,
//! and its name where the pages' tabs keep their room beside it; pressed, it
//! shows the profiles the page can be in instead (ADR-0088).
use super::*;
use crate::app::browser_profiles::{PRIVATE, there};

/// Written as the names in the strip are.
const STYLE: Style = Style::Message;
const PAD: f64 = 8.0;
/// The mark, and the chevron after the name, with the gaps beside them.
const MARK: f64 = 16.0;
const GAP: f64 = 6.0;
const DOWN: f64 = 11.0;
/// The most a name takes: the menu has all of it.
const NAME: f64 = 120.0;
/// What stands for a profile before its name: the first letter of one of the
/// person's in its colour, a head for Default and the glasses of Private.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Letter(char, [u8; 3]),
    Default,
    Private,
}

impl Sign {
    /// Of the profile a page says is `id`, called `name` and marked with
    /// `colour`.
    pub fn of(id: &str, name: &str, colour: Option<[u8; 3]>) -> Sign {
        match (there(id).1, colour) {
            (PRIVATE, _) => Sign::Private,
            (_, Some(colour)) => Sign::Letter(name.chars().next().and_then(|c| c.to_uppercase().next()).unwrap_or(' '), colour),
            _ => Sign::Default,
        }
    }

    /// Drawn in the middle of `r`, `side` points wide.
    pub fn draw(&self, p: &mut Paint<'_, '_>, r: Rect, side: f64, ink: Rgb) {
        let wide = p.px(side);
        let at = Rect { x: r.x + (r.width - wide) / 2, y: r.y + (r.height - wide) / 2, width: wide, height: wide };
        match self {
            Sign::Letter(letter, colour) => {
                p.fill(at, side * 0.3, tint(*colour, 0xff));
                p.text(at, letter.encode_utf8(&mut [0; 4]), if side < 17. { Style::Count } else { Style::Chip }, Align::Center, [0xff; 3]);
            }
            Sign::Default => p.sized(at, Icon::User, side - 1., ink),
            Sign::Private => p.sized(at, Icon::Private, side, ink),
        }
    }
}

impl Bar {
    /// Takes in what the profiles that pages can be in are called here, and
    /// their marks: whether any of it is new.
    pub fn name_profiles(&mut self, profiles: Vec<(String, String, Option<[u8; 3]>)>) -> bool {
        if self.browsers.profiles == profiles {
            return false;
        }
        self.browsers.profiles = profiles;
        self.measured = false;
        self.lay_out(self.size, self.scale);
        true
    }

    /// The profile a page is in: how a page says it, and its name. None while
    /// the browser has not told it yet, and of a page that another window
    /// shows.
    pub fn page_profile(&self, key: u32) -> Option<(&str, &str)> {
        let state = self.browsers.state(key).filter(|state| !state.profile.is_empty() && !self.is_elsewhere(key))?;
        Some((state.profile.as_str(), self.browsers.profile_name(&state.profile)?))
    }

    /// How wide the button of page `key` is where it says its name: none while
    /// there is nothing to say.
    pub(super) fn profile_wide(&self, key: u32) -> Option<i32> {
        let (_, name) = self.page_profile(key)?;
        Some(self.px(PAD + MARK + GAP + GAP + DOWN + PAD) + self.wide(STYLE, name).min(self.px(NAME)))
    }

    /// Draws it: a face where the pointer is.
    pub(super) fn profile_marks(&self, key: u32, r: Rect, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let Some((id, name)) = self.page_profile(key) else { return };
        let c = &theme.chrome;
        let over = crate::app::look::lit(r, self.pointer.is_some_and(|(x, y)| r.contains(x, y))) || self.lit.get() == Some(Button::PageProfile(key));
        let sign = Sign::of(id, name, self.browsers.profile_colour(id));
        let mut p = Paint { marks, scale: self.scale };
        if over {
            p.fill(r, 7., c.hover);
        }
        let ink = if over { c.label } else { c.secondary };
        if r.width <= r.height {
            return sign.draw(&mut p, r, MARK, ink);
        }
        let mark = Rect { x: r.x + p.px(PAD), width: p.px(MARK), ..r };
        sign.draw(&mut p, mark, MARK, ink);
        let x = mark.x + mark.width + p.px(GAP);
        let down = Rect { x: r.x + r.width - p.px(PAD + DOWN), width: p.px(DOWN), ..r };
        p.text(Rect { x, width: down.x - p.px(GAP) - x + 1, ..r }, name, STYLE, Align::Start, ink);
        p.sized(down, Icon::Down, DOWN, ink);
    }

    /// The names it can say, to be measured.
    pub(super) fn profile_texts(&self) -> impl Iterator<Item = (Style, String)> + '_ {
        self.browsers.profiles.iter().map(|(_, name, _)| (STYLE, name.clone()))
    }

    /// What the pointer resting on it says.
    pub(super) fn profile_tip(&self, button: Button) -> Option<String> {
        let Button::PageProfile(key) = button else { return None };
        let (id, name) = self.page_profile(key)?;
        let says = if there(id).1 == PRIVATE { "This page is private and keeps nothing once it closes".to_owned() } else { format!("This page is in the browser profile {name}") };
        Some(crate::app::shortcuts::hint(&format!("{says}: press for another"), crate::app::menus::Command::SwitchBrowserProfile))
    }

    /// What `describe` says after its place.
    pub(super) fn profile_words(&self, key: u32) -> String {
        self.page_profile(key).map(|(_, name)| format!(" {name}")).unwrap_or_default()
    }
}

//! What a page's tab and the line over a page say beside its title: the
//! profile it is in, by its colour or as Private; the sound it plays, or
//! that it is muted; and how many errors it had since it last loaded. The
//! last two are pressed: one mutes the page or lets it play again, the
//! other shows the errors.
use super::*;
use crate::app::browser_pane::PageState;

impl Bar {
    /// The marks pressed at the right end of a page's tab or of the line
    /// over it, `end` being where they stop: errors last, the sound before.
    pub(super) fn page_marks(&self, key: u32, r: Rect, end: i32) -> Vec<(Button, Rect)> {
        let Some(state) = self.browsers.state(key) else { return Vec::new() };
        let side = self.px(20.);
        let mut end = end;
        let mut marks = Vec::new();
        if state.errors > 0 {
            let wide = self.wide(Style::Count, &errors_word(state.errors)) + self.px(22.);
            end -= wide;
            marks.push((Button::PageErrors(key), Rect { x: end, y: r.y + (r.height - side) / 2, width: wide, height: side }));
            end -= self.px(2.);
        }
        if state.sound || state.muted {
            end -= side;
            marks.push((Button::PageSound(key), Rect { x: end, y: r.y + (r.height - side) / 2, width: side, height: side }));
        }
        marks
    }

    /// Where the marks of the page on a tab stop: where its cross is.
    fn tab_marks_end(&self, r: Rect) -> i32 {
        r.x + r.width - self.px(26.)
    }

    /// The mark pressed at a pixel, on a tab or on the line over a page.
    pub(super) fn page_mark_at(&self, x: f64, y: f64) -> Option<Button> {
        let on_tabs = self.page_tabs().into_iter().map(|(key, r)| (key, r, self.tab_marks_end(r)));
        let on_lines = self.browsers.slots.iter().filter_map(|slot| {
            let line = slot.header()?;
            Some((slot.key, line, self.page_buttons(line).0.x - self.px(4.)))
        });
        on_tabs
            .chain(on_lines)
            .filter(|(_, r, _)| r.contains(x, y))
            .find_map(|(key, r, end)| self.page_marks(key, r, end).into_iter().find(|(_, at)| at.contains(x, y)).map(|(button, _)| button))
    }

    /// Draws a page's marks, its tab's or its line's: where its title must
    /// end so as not to run into them.
    pub(super) fn draw_page_marks(&self, key: u32, r: Rect, end: i32, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> i32 {
        let Some(state) = self.browsers.state(key) else { return end };
        let c = &theme.chrome;
        let laid = self.page_marks(key, r, end);
        let mut title_end = end;
        for (button, at) in &laid {
            title_end = title_end.min(at.x - self.px(4.));
            let over = self.pointer.is_some_and(|(x, y)| at.contains(x, y));
            let mut p = Paint { marks, scale: self.scale };
            match button {
                Button::PageErrors(_) => {
                    let red = theme.status_label("error");
                    p.fill(*at, 6., tint(red, if over { 0x40 } else { 0x26 }));
                    p.sized(Rect { x: at.x + p.px(3.), width: p.px(16.), ..*at }, Icon::Warn, 13., red);
                    p.text(Rect { x: at.x + p.px(18.), width: at.width - p.px(20.), ..*at }, &errors_word(state.errors), Style::Count, Align::Start, red);
                }
                _ => {
                    if over {
                        p.fill(*at, 6., c.tab);
                    }
                    let (icon, ink) = if state.muted { (Icon::SpeakerOff, c.secondary) } else { (Icon::Speaker, if over { c.label } else { c.secondary }) };
                    p.sized(*at, icon, 13., ink);
                }
            }
        }
        title_end
    }

    /// The tab's mark of its profile: a dot of its colour over the globe,
    /// or the glasses of Private instead of it.
    pub(super) fn page_profile_mark(&self, key: u32, r: Rect, points: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> bool {
        let Some(state) = self.browsers.state(key) else { return false };
        let mut p = Paint { marks, scale: self.scale };
        if state.profile == crate::app::browser_profiles::PRIVATE {
            p.sized(r, Icon::Private, points, theme.chrome.secondary);
            return true;
        }
        if let Some(colour) = self.browsers.profile_colour(&state.profile) {
            p.sized(r, Icon::Browser, points, theme.chrome.secondary);
            let side = p.px(7.);
            let edge = p.px(1.5).max(1);
            let middle = (r.x + r.width / 2, r.y + r.height / 2);
            let dot = Rect { x: middle.0 + p.px(points / 2.) - side + p.px(1.), y: middle.1 + p.px(points / 2.) - side + p.px(1.), width: side, height: side };
            let behind = tint(theme.chrome.card, 255);
            p.fill(Rect { x: dot.x - edge, y: dot.y - edge, width: side + 2 * edge, height: side + 2 * edge }, 5., behind);
            p.fill(dot, 3.5, tint(colour, 255));
            return true;
        }
        false
    }

    /// What a page's tip adds: the profile it is in, but Default.
    pub(super) fn page_profile_name(&self, key: u32) -> Option<&str> {
        let state = self.browsers.state(key)?;
        self.browsers.profile_name(&state.profile).filter(|_| state.profile != crate::app::browser_profiles::DEFAULT && !state.profile.is_empty())
    }

    /// `browser-page KEY profile=ID [muted] [sound] errors=N elements=N
    /// [pointing]`, and the marks pressed: a line each.
    pub(super) fn describe_page_marks(&self, text: &mut String) {
        use std::fmt::Write as _;
        for key in self.browsers.keys() {
            let Some(PageState { profile, muted, sound, errors, elements, pointing, .. }) = self.browsers.state(key) else { continue };
            let flag = |on: bool, word: &str| if on { format!(" {word}") } else { String::new() };
            let _ = writeln!(
                text,
                "browser-page {key} profile={}{}{} errors={errors} elements={elements}{}",
                if profile.is_empty() { "default" } else { profile },
                flag(*muted, "muted"),
                flag(*sound, "sound"),
                flag(*pointing, "pointing"),
            );
        }
        for (key, tab) in self.page_tabs() {
            for (button, r) in self.page_marks(key, tab, self.tab_marks_end(tab)) {
                let _ = writeln!(text, "button {} {r}", button.name());
            }
        }
        for slot in &self.browsers.slots {
            if let Some(line) = slot.header() {
                for (button, r) in self.page_marks(slot.key, line, self.page_buttons(line).0.x - self.px(4.)) {
                    let _ = writeln!(text, "button {} {r}", button.name());
                }
            }
        }
    }

    /// The pages with tabs of their own, and their tabs.
    fn page_tabs(&self) -> Vec<(u32, Rect)> {
        self.browsers.keys().filter(|&key| self.browsers.host(key).is_none()).filter_map(|key| Some((key, self.tab_rect(key)?))).collect()
    }

    /// Where the title on a page's tab ends: before its marks.
    pub(super) fn page_tab_end(&self, key: u32, tab: Rect, end: i32, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> i32 {
        let ends = self.tab_marks_end(tab);
        self.draw_page_marks(key, tab, ends, theme, marks).min(end)
    }
}

/// How the number of a page's errors is written: 99+ past that.
fn errors_word(errors: usize) -> String {
    if errors > 99 { "99+".into() } else { errors.to_string() }
}

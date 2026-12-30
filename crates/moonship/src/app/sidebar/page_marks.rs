//! What a page's tab and the line over a page say beside its title: the
//! profile it is in, by its colour or as Private; the sound it plays, or
//! that it is muted; and how many errors it had since it last loaded. The
//! last two are pressed: one mutes the page or lets it play again, the
//! other shows the errors. While elements are pointed at in a page, a line
//! over it says so, how many are kept, and has Send and Done Pointing.
use super::*;
use crate::app::browser_pane::PageState;
use crate::app::browser_profiles::{DEFAULT, PRIVATE, there};

/// The words of the pointing line's Send: as the page's menu has them.
fn send_words(elements: usize) -> String {
    if elements == 1 { "Send 1 Element…".to_owned() } else { format!("Send {elements} Elements…") }
}

/// From the left of a page's tab past its globe and the first letters of
/// its name.
const NAMED: f64 = 64.0;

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
        // A tab with no room for both and a few letters of its name keeps
        // the errors and the name: its menu mutes the page too.
        if (state.sound || state.muted) && end - side >= r.x + self.px(NAMED) {
            end -= side;
            marks.push((Button::PageSound(key), Rect { x: end, y: r.y + (r.height - side) / 2, width: side, height: side }));
        }
        marks
    }

    /// The page in front that is a tab of its own, or zoomed: it has no line
    /// of its own over it, so that its menu is in the strip.
    pub(super) fn page_alone(&self) -> Option<u32> {
        let shows = |key: u32| self.browsers.host(key).is_none() || self.zoomed_page() == Some(key);
        self.browsers.selection().filter(|&key| shows(key) && self.new_work.is_none() && !self.file_replaces_terminal())
    }

    /// The room a page's marks take on its tab, with the gap before them.
    pub(super) fn page_marks_wide(&self, key: u32) -> i32 {
        let wide = self.px(1000.);
        self.page_marks(key, Rect { width: wide, ..Rect::default() }, wide).last().map_or(0, |(_, r)| wide - r.x + self.px(4.))
    }

    /// Where the marks of the page on a tab stop: where its cross is.
    fn tab_marks_end(&self, r: Rect) -> i32 {
        r.x + r.width - self.px(26.)
    }

    /// The buttons of the line over a page: of a computer that does not
    /// answer the one that leads back to it, else those of pointing.
    fn notice_buttons(&self, key: u32, line: Rect) -> Vec<(Button, Rect)> {
        if self.lost.is_some() { self.away_button(key, line).into_iter().collect() } else { self.pointing_buttons(key, line) }
    }

    /// The buttons of the line that says elements are pointed at in a
    /// page: Send, where some are kept, then Done Pointing at its end.
    pub(super) fn pointing_buttons(&self, key: u32, line: Rect) -> Vec<(Button, Rect)> {
        let elements = self.browsers.state(key).map_or(0, |state| state.elements);
        let high = self.px(24.);
        let y = line.y + (line.height - high) / 2;
        let mut right = line.x + line.width - self.px(8.);
        let mut buttons = Vec::new();
        let words = [(Button::PageDone(key), "Done Pointing".to_owned())].into_iter().chain((elements > 0).then(|| (Button::PageSend(key), send_words(elements))));
        for (button, words) in words {
            let wide = crate::app::look::small_wide(&words, self.scale);
            right -= wide;
            buttons.push((button, Rect { x: right, y, width: wide, height: high }));
            right -= self.px(8.);
        }
        buttons.reverse();
        buttons
    }

    /// Draws the line that says elements are pointed at in a page: a dot,
    /// what goes on, how many are kept, and its buttons.
    pub(super) fn pointing_marks(&self, key: u32, line: Rect, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let c = &theme.chrome;
        let elements = self.browsers.state(key).map_or(0, |state| state.elements);
        let buttons = self.pointing_buttons(key, line);
        let mut p = Paint { marks, scale: self.scale };
        p.fill(Rect { y: line.y + line.height - p.px(1.).max(1), height: p.px(1.).max(1), ..line }, 0., theme.edge());
        let side = p.px(7.);
        let dot = Rect { x: line.x + p.px(16.), y: line.y + (line.height - side) / 2, width: side, height: side };
        p.fill(dot, 3.5, tint(theme.accent(), 255));
        let x = dot.x + side + p.px(9.);
        let end = buttons.first().map_or(line.x + line.width, |(_, r)| r.x) - p.px(8.);
        const SAYS: &str = "Pointing at elements";
        let wide = |style: Style, words: &str| (style.wide(words) * self.scale).ceil() as i32;
        let says = wide(Style::Title, SAYS);
        p.text(Rect { x, width: (end - x).max(0).min(says + 1), ..line }, SAYS, Style::Title, Align::Start, c.label);
        let kept = format!("{elements} kept");
        let at = x + says + p.px(8.);
        if elements > 0 && at + wide(Style::Quiet, &kept) <= end {
            p.text(Rect { x: at, width: end - at, ..line }, &kept, Style::Quiet, Align::Start, c.secondary);
        }
        for (button, r) in buttons {
            let words = if matches!(button, Button::PageSend(_)) { send_words(elements) } else { "Done Pointing".to_owned() };
            let over = self.pointer.is_some_and(|(x, y)| r.contains(x, y));
            crate::app::look::small(&mut p, r, &words, crate::app::look::State::hover(over), theme);
        }
    }

    /// The mark pressed at a pixel, on a tab or on the line over a page.
    pub(super) fn page_mark_at(&self, x: f64, y: f64) -> Option<Button> {
        let pointing = self.pages_in_sight().iter().filter_map(|slot| Some((slot.key, slot.notice_line()?))).find(|(_, line)| line.contains(x, y));
        if let Some((key, line)) = pointing {
            return self.notice_buttons(key, line).into_iter().find(|(_, r)| r.contains(x, y)).map(|(button, _)| button);
        }
        self.marks_shown().into_iter().find(|(_, at)| at.contains(x, y)).map(|(button, _)| button)
    }

    /// Every mark pressed on the pages' tabs and on the lines over pages.
    fn marks_shown(&self) -> Vec<(Button, Rect)> {
        let on_tabs = self.page_tabs().into_iter().map(|(key, r)| (key, r, self.tab_marks_end(r)));
        on_tabs.chain(self.page_lines()).flat_map(|(key, r, end)| self.page_marks(key, r, end)).collect()
    }

    /// The lines over pages that stand beside Terminals, or over the one
    /// zoomed, and where each page's marks stop on its own.
    fn page_lines(&self) -> Vec<(u32, Rect, i32)> {
        let beside = self.pages_in_sight().iter().filter_map(|slot| slot.header().map(|line| (slot.key, line, self.page_buttons(slot.key, line)[0].1.x - self.px(4.))));
        let zoomed = self.zoomed_page().and_then(|key| Some((key, self.zoom_line()?.1, self.unzoom_button()?.0.x - self.px(8.))));
        beside.chain(zoomed).collect()
    }

    /// Where a page's mark is, for its menu to stand under: the one under
    /// the pointer where its tab and the line over it both have it.
    pub(super) fn page_mark_rect(&self, button: Button) -> Option<Rect> {
        let mut places: Vec<Rect> = self.marks_shown().into_iter().filter(|(mark, _)| *mark == button).map(|(_, r)| r).collect();
        places.sort_by_key(|r| !self.pointer.is_some_and(|(x, y)| r.contains(x, y)));
        places.first().copied()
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
            let over = crate::app::look::lit(*at, self.pointer.is_some_and(|(x, y)| at.contains(x, y)));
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
        if there(&state.profile).1 == PRIVATE {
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
        self.browsers.profile_name(&state.profile).filter(|_| there(&state.profile).1 != DEFAULT && !state.profile.is_empty())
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
        for (button, r) in self.marks_shown() {
            let _ = writeln!(text, "button {} {r}", button.name());
        }
        for slot in &self.browsers.slots {
            // `pointing KEY RECT N kept`, and its buttons.
            if let Some(line) = slot.notice_line() {
                if let Some((says, _)) = &self.lost {
                    let _ = writeln!(text, "page-away {} {line} {says}", slot.key);
                } else {
                    let elements = self.browsers.state(slot.key).map_or(0, |state| state.elements);
                    let _ = writeln!(text, "pointing {} {line} {elements} kept", slot.key);
                }
                for (button, r) in self.notice_buttons(slot.key, line) {
                    let _ = writeln!(text, "button {} {r}", button.name());
                }
            }
        }
    }

    /// Draws what a page is called: where `r` has no room for all of it, its
    /// title is cut and the port of its server stays.
    pub(super) fn draw_page_title(&self, key: u32, r: Rect, style: Style, ink: Rgb, marks: &mut Vec<Mark<'_>>) {
        let title = self.name(key);
        let mut p = Paint { marks, scale: self.scale };
        let wide = |words: &str| (style.wide(words) * self.scale).ceil() as i32;
        if let Some(port) = self.browsers.port(key).map(|port| format!(" · {port}"))
            && wide(&title) > r.width
            && let Some(name) = title.strip_suffix(&port)
        {
            let name = crate::app::page::cut(style, name, r.width - wide(&port), self.scale);
            if !name.is_empty() {
                let at = wide(&name);
                p.text(Rect { width: at + 1, ..r }, &name, style, Align::Start, ink);
                return p.text(Rect { x: r.x + at, width: r.width - at, ..r }, &port, style, Align::Start, ink);
            }
        }
        p.text(r, &title, style, Align::Start, ink);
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

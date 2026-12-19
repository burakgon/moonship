//! A window of a plan as a row, the same on the Agents page and in the
//! popover of the bar: its name, what is left in bold and in its tone, a
//! bar 8 points high with a tick for the pace, and when it starts anew.
use super::super::{
    card::{Paint, tint},
    glyphs::Style,
    new_tab::{self, Tone},
    renderer::Align,
    sidebar::Rect,
    theme::Theme,
};

use crate::usage::{Kind, Window};
use std::sync::atomic::{AtomicU64, Ordering};

/// The widths of a row's columns and the air between them, in points: the
/// bar has what is left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Columns {
    pub name: f64,
    pub left: f64,
    pub resets: f64,
    pub gap: f64,
}

/// As the page has them, and the popover.
pub const PAGE: Columns = Columns { name: 84., left: 70., resets: 126., gap: 12. };
pub const POPOVER: Columns = Columns { name: 76., left: 66., resets: 118., gap: 12. };
/// The least the bar is given before the columns narrow, and below which
/// it is left out.
const LEAST_BAR: f64 = 60.;
const NO_BAR: f64 = 36.;

/// The clock the page and the popover read: the computer's, or one a test
/// set through the window's seam, in seconds since 1970.
static CLOCK: AtomicU64 = AtomicU64::new(0);

/// Sets the clock, or with 0 gives it back to the computer.
pub fn set_clock(at: u64) {
    CLOCK.store(at, Ordering::Relaxed);
}

pub fn now() -> u64 {
    match CLOCK.load(Ordering::Relaxed) {
        0 => new_tab::now(),
        at => at,
    }
}

/// A window's name: `5 hours`, `Week`, `Opus week`, as its words in a row
/// of the start card begin.
pub fn name(window: &Window) -> String {
    let kind = match window.kind {
        Kind::FiveHours => "5 hours",
        Kind::Week => "week",
        Kind::Month => "month",
        Kind::Other => "limit",
    };
    match window.scope.as_str() {
        "" => format!("{}{}", kind[..1].to_uppercase(), &kind[1..]),
        scope => format!("{scope} {kind}"),
    }
}

/// What is left of it, and its tone, by `left_of`: `90% left`, or `used up`
/// where nothing is.
pub fn left(window: &Window) -> (String, Tone) {
    match new_tab::left_of(window) {
        // No failure: in the waiting colour (0.30).
        (_, Tone::Error) => ("used up".to_owned(), Tone::Warning),
        (left, tone) => (format!("{left}% left"), tone),
    }
}

/// When it starts anew, where its agent says, as every place says it
/// (0.30): `resets 18:44`, `resets Sun 09:00`; one used up `until 09:00`,
/// so that its row reads "used up until 09:00".
pub fn resets(window: &Window, now: u64, offset: i64) -> Option<String> {
    let at = window.resets?;
    let when = crate::usage::when(at, now, offset);
    Some(if window.used >= 100.0 { format!("until {when}") } else { format!("resets {when}") })
}

/// How long a window is, ending at `resets`, where that is known: five
/// hours, a week, or the month before the day it starts anew.
pub fn length(kind: Kind, resets: u64) -> Option<u64> {
    match kind {
        Kind::FiveHours => Some(5 * 3600),
        Kind::Week => Some(7 * 86_400),
        Kind::Month => {
            let (year, month, _) = crate::crash::civil(resets / 86_400);
            let (year, month) = if month == 1 { (year - 1, 12) } else { (year, month - 1) };
            let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
            let days = match month {
                2 if leap => 29,
                2 => 28,
                4 | 6 | 9 | 11 => 30,
                _ => 31,
            };
            Some(days * 86_400)
        }
        Kind::Other => None,
    }
}

/// Where the tick for the pace stands on the bar, from its start: the share
/// of the window's time still ahead, where its length is known and its
/// agent tells when it starts anew. A bar that ends before it is used
/// faster than it lasts.
pub fn pace(window: &Window, now: u64) -> Option<f32> {
    let resets = window.resets?;
    let length = length(window.kind, resets)?;
    Some((resets.saturating_sub(now) as f64 / length as f64).clamp(0., 1.) as f32)
}

/// `text` as it fits in `room` points: whole, or shortened in its middle
/// so that both its ends are read, "Claude and … week" (0.31).
pub fn middle(text: &str, style: Style, room: f64) -> String {
    if style.wide(text) <= room {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    // As much of both ends as fits, the end a little less than the start.
    for keep in (2..chars.len()).rev() {
        let tail = keep * 2 / 5;
        let head = keep - tail;
        let head: String = chars[..head].iter().collect::<String>().trim_end().to_owned();
        let tail: String = chars[chars.len() - tail..].iter().collect::<String>().trim_start().to_owned();
        let said = format!("{head} … {tail}");
        if style.wide(&said) <= room {
            return said;
        }
    }
    chars.first().map(|first| format!("{first}…")).unwrap_or_default()
}

/// The columns of a card whose rows name `names`: the name's column as
/// wide as the longest needs, the same for every row so that the bars
/// stand in one line, up to what leaves the bar its least in `width`
/// points (0.31).
pub fn fitted(columns: Columns, names: &[String], width: f64) -> Columns {
    let widest = names.iter().map(|name| Style::Entry.wide(name).ceil()).fold(columns.name, f64::max);
    let most = (width - columns.left - columns.resets - 3. * columns.gap - LEAST_BAR).max(columns.name);
    Columns { name: widest.min(most), ..columns }
}

/// Where a row's parts lie in `r`, in pixels: the name, what is left, the
/// bar (none where too narrow) and when it starts anew.
pub fn lay_out(r: Rect, columns: Columns, scale: f64) -> [Option<Rect>; 4] {
    let px = |n: f64| (n * scale).round() as i32;
    let mut c = columns;
    let room = f64::from(r.width) / scale;
    // Narrow, the words of when it starts anew give way first, then the
    // name's; then the bar goes.
    let bar = |c: &Columns| room - c.name - c.left - c.resets - 3. * c.gap;
    if bar(&c) < LEAST_BAR {
        c.resets = (c.resets - (LEAST_BAR - bar(&c))).max(92.);
    }
    if bar(&c) < LEAST_BAR {
        c.name = (c.name - (LEAST_BAR - bar(&c))).max(64.);
    }
    let shown = bar(&c) >= NO_BAR;
    let at = |x: f64, wide: f64| Rect { x: r.x + px(x), y: r.y, width: px(wide), height: r.height };
    let name = at(0., c.name);
    let left = at(c.name + c.gap, c.left);
    // Too narrow even for that: when it starts anew has what is left after
    // what is left, cut.
    let resets_x = (r.x + r.width - px(c.resets)).max(left.x + left.width + px(c.gap)).min(r.x + r.width);
    let resets = Rect { x: resets_x, width: r.x + r.width - resets_x, ..r };
    let bar = shown.then(|| {
        let x = c.name + c.gap + c.left + c.gap;
        Rect { x: r.x + px(x), y: r.y, width: resets.x - px(c.gap) - (r.x + px(x)), height: r.height }
    });
    [Some(name), Some(left), bar, Some(resets)]
}

/// Draws a window as a row in `r`.
pub fn draw(p: &mut Paint<'_, '_>, r: Rect, window: &Window, columns: Columns, clock: (u64, i64), theme: &Theme) {
    draw_as(p, r, window, columns, clock, false, theme);
}

/// What is left of it, or with `used` what is used, in words, and its
/// tone: `30% used`; used up is said so either way (0.31).
pub fn said(window: &Window, used: bool) -> (String, Tone) {
    let (words, tone) = left(window);
    if !used || window.used >= 100.0 {
        return (words, tone);
    }
    (format!("{}% used", 100 - new_tab::left_of(window).0.round() as i32), tone)
}

/// Draws a window as a row in `r`, saying what is used where `used`.
pub fn draw_as(p: &mut Paint<'_, '_>, r: Rect, window: &Window, columns: Columns, (now, offset): (u64, i64), used: bool, theme: &Theme) {
    let c = &theme.chrome;
    let [name_at, left_at, bar_at, resets_at] = lay_out(r, columns, p.scale);
    let (words, tone) = said(window, used);
    let ink = if tone == Tone::Plain { c.label } else { new_tab::ink(tone, theme) };
    if let Some(at) = name_at {
        p.text(at, &middle(&name(window), Style::Entry, f64::from(at.width) / p.scale), Style::Entry, Align::Start, c.secondary);
    }
    if let Some(at) = left_at {
        p.text(at, &words, Style::Tab, Align::Start, ink);
    }
    if let Some(at) = bar_at {
        let high = p.px(8.);
        let bar = Rect { y: at.y + (at.height - high) / 2, height: high, ..at };
        p.fill(bar, 4., c.rule);
        let share = new_tab::left_of(window).0 / 100.;
        let wide = (f64::from(bar.width) * f64::from(share)).round() as i32;
        if wide > 0 {
            p.fill(Rect { width: wide.max(high), ..bar }, 4., tint(crate::app::marks::stroke(tone, theme), 0xff));
        }
        if let Some(pace) = pace(window, now) {
            let (w, h) = (p.px(2.).max(1), p.px(14.));
            let x = bar.x + (f64::from(bar.width) * f64::from(pace)).round() as i32 - w / 2;
            p.fill(Rect { x: x.clamp(bar.x, bar.x + bar.width - w), y: bar.y + (bar.height - h) / 2, width: w, height: h }, 1., tint(c.label, 0xd9));
        }
    }
    if let (Some(at), Some(words)) = (resets_at, resets(window, now, offset)) {
        p.text(at, &words, Style::Message, Align::End, c.tertiary);
    }
}

/// A window as the seam says it: its tone, the pace where it has one, its
/// name, what is left and when it starts anew.
pub fn describe(window: &Window, clock: (u64, i64)) -> String {
    describe_as(window, clock, false)
}

/// The same, saying what is used where `used`.
pub fn describe_as(window: &Window, (now, offset): (u64, i64), used: bool) -> String {
    let (words, tone) = said(window, used);
    let tone = match tone {
        _ if window.used >= 100.0 => "out",
        Tone::Plain => "plain",
        Tone::Warning => "low",
        Tone::Error => "out",
    };
    let pace = pace(window, now).map(|pace| format!(" pace {pace:.2}")).unwrap_or_default();
    let resets = resets(window, now, offset).map(|words| format!(" | {words}")).unwrap_or_default();
    format!("{tone}{pace} | {} | {words}{resets}", name(window))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(kind: Kind, scope: &str, used: f32, resets: Option<u64>) -> Window {
        Window { kind, scope: scope.into(), used, resets, binds: false }
    }

    #[test]
    fn a_rows_words_are_those_of_the_start_card_with_when_it_starts_anew_always() {
        // Thursday 2026-12-17 12:00 UTC, three hours east.
        let (now, east) = (1_797_508_800, 3 * 3600);
        let week = window(Kind::Week, "", 76., Some(now + 3 * 86_400));
        let opus = window(Kind::Week, "Opus", 6., Some(now + 3 * 86_400));
        let five = window(Kind::FiveHours, "", 10., Some(now + 2 * 3600 + 48 * 60));
        let out = window(Kind::Week, "Fable", 100., Some(now + 3600));
        // What is left and its tone, as the start's words have them.
        for w in [&week, &opus, &five] {
            let (share, tone) = new_tab::left_of(w);
            assert_eq!(left(w), (format!("{share}% left"), tone));
        }
        assert_eq!(left(&out).1, Tone::Warning);
        assert_eq!((name(&opus), left(&opus).0), ("Opus week".into(), "94% left".into()));
        assert_eq!(left(&week), ("24% left".into(), Tone::Warning));
        assert_eq!(left(&out), ("used up".into(), Tone::Warning));
        assert_eq!(resets(&out, now, east).unwrap(), "until 16:00");
        // When it starts anew, plenty left or not.
        assert_eq!(resets(&opus, now, east).unwrap(), format!("resets {}", crate::usage::when(now + 3 * 86_400, now, east)));
        assert_eq!(resets(&opus, now, east).unwrap(), "resets Sun 15:00");
        // Five hours too, by the clock as everywhere.
        assert_eq!(resets(&five, now, east).unwrap(), "resets 17:48");
        assert_eq!(resets(&window(Kind::FiveHours, "", 1., None), now, east), None);
    }

    #[test]
    fn the_tick_stands_at_the_share_of_the_windows_time_still_ahead_where_its_length_is_known() {
        let now = 1_797_508_800;
        // Two hours and a half of five ahead: half.
        assert_eq!(pace(&window(Kind::FiveHours, "", 10., Some(now + 9000)), now), Some(0.5));
        // A day of a week ahead.
        let day = pace(&window(Kind::Week, "", 10., Some(now + 86_400)), now).unwrap();
        assert!((day - 1. / 7.).abs() < 1e-6, "{day}");
        // A month that starts anew on 18 January: December's 31 days.
        let january = 1_800_230_400; // 2027-01-18 00:00 UTC
        assert_eq!(length(Kind::Month, january), Some(31 * 86_400));
        assert_eq!(length(Kind::Month, 1_771_372_800), Some(31 * 86_400)); // 2026-02-18: January's.
        assert_eq!(length(Kind::Month, 1_773_792_000), Some(28 * 86_400)); // 2026-03-18: February's.
        assert_eq!(length(Kind::Month, 1_710_720_000), Some(29 * 86_400)); // 2024-03-18: a leap February.
        // Unknown where its length is, or when it starts anew; past, none
        // of it is ahead.
        assert_eq!(pace(&window(Kind::Other, "", 10., Some(now + 60)), now), None);
        assert_eq!(pace(&window(Kind::Week, "", 10., None), now), None);
        assert_eq!(pace(&window(Kind::Week, "", 10., Some(now - 60)), now), Some(0.));
        assert_eq!(describe(&window(Kind::FiveHours, "", 10., Some(now + 9000)), (now, 0)), "plain pace 0.50 | 5 hours | 90% left | resets 14:30");
        assert_eq!(describe(&window(Kind::Other, "Gemini", 90., None), (now, 0)), "low | Gemini limit | 10% left");
    }

    #[test]
    fn a_rows_parts_lie_apart_and_the_bar_goes_last_as_it_narrows() {
        for scale in [1., 2.] {
            let r = |points: f64| Rect { x: 0, y: 0, width: (points * scale) as i32, height: (30. * scale) as i32 };
            let wide = lay_out(r(563.), PAGE, scale);
            assert_eq!(wide[2].unwrap().width, ((563. - 84. - 70. - 126. - 36.) * scale).round() as i32);
            for points in [563., 420., 388., 340., 300., 290., 260., 200.] {
                let parts: Vec<Rect> = lay_out(r(points), PAGE, scale).into_iter().flatten().collect();
                for pair in parts.windows(2) {
                    assert!(pair[0].x + pair[0].width <= pair[1].x, "{points}@{scale}: {parts:?}");
                }
                assert!(parts.last().is_some_and(|last| last.x + last.width <= r(points).width));
            }
            assert!(lay_out(r(260.), PAGE, scale)[2].is_none());
            assert!(lay_out(r(388.), PAGE, scale)[2].is_some());
        }
    }

    #[test]
    fn a_name_too_long_for_its_column_is_shortened_in_its_middle_and_one_that_fits_is_whole() {
        let name = "Claude and GPT models week";
        assert_eq!(middle(name, Style::Entry, 500.), name);
        let short = middle(name, Style::Entry, Style::Entry.wide(name) * 0.7);
        assert!(short.starts_with("Claude") && short.ends_with("week") && short.contains(" … "), "{short}");
        // The column is as wide as the longest name, never past the bar's least.
        let names = ["Week".to_owned(), "Gemini 5 hours".to_owned()];
        let wide = fitted(POPOVER, &names, 448.);
        assert!(wide.name >= Style::Entry.wide("Gemini 5 hours").ceil() && wide.name > POPOVER.name);
        assert_eq!(fitted(POPOVER, &["Week".to_owned()], 448.).name, POPOVER.name);
        let long = fitted(POPOVER, &[name.repeat(4)], 448.);
        assert_eq!(long.name, 448. - POPOVER.left - POPOVER.resets - 3. * POPOVER.gap - LEAST_BAR);
    }
}

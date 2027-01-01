//! How the words of the chats look, beside how large they are: the room
//! between their lines, how far they stand out from what lies behind them, and
//! the font and the size of the code among them. The settings keep it, and
//! their file says of it only what is not as usual.

use crate::app::theme::{Rgb, Theme, between, contrast, readable};
use std::cell::Cell;
use std::fmt;
use std::ops::RangeInclusive;

pub const NAMES: [&str; 4] = ["chat-line-height", "chat-contrast", "chat-code-font", "chat-code-size"];

/// What of it has a row in Settings › Chat, in the order of `NAMES`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reads {
    Line,
    Contrast,
    Font,
    Code,
}

impl Reads {
    pub const ALL: [Reads; 4] = [Reads::Line, Reads::Contrast, Reads::Font, Reads::Code];
    /// Code in the font of the Terminals, as the menu of fonts has it.
    pub const SAME: &str = "Same as Terminal";

    pub fn named(name: &str) -> Option<Reads> {
        NAMES.iter().position(|one| *one == name).map(|at| Reads::ALL[at])
    }

    pub fn setting(self) -> &'static str {
        NAMES[self as usize]
    }

    pub fn title(self) -> &'static str {
        match self {
            Reads::Line => "Line height",
            Reads::Contrast => "Contrast",
            Reads::Font => "Code font",
            Reads::Code => "Code size",
        }
    }

    /// The words Search finds it by.
    pub fn finds(self) -> &'static str {
        match self {
            Reads::Line => "line height spacing leading chat text reading lines",
            Reads::Contrast => "contrast chat text darker brighter softer sharper reading accessibility",
            Reads::Font => "code font typeface family mono monospaced chat",
            Reads::Code => "code size font bigger smaller larger points chat",
        }
    }

    pub fn says(self) -> Option<&'static str> {
        (self == Reads::Contrast).then_some("How far words stand out from what is behind them. They can be read at every one.")
    }
}

/// How high a line may be, in tenths of the size of its words.
pub const LINES: RangeInclusive<u8> = 13..=22;
pub const LINE: u8 = 16;
/// How far words may stand out, in percent of how they do in the theme.
pub const CONTRASTS: RangeInclusive<u8> = 50..=150;
const CONTRAST: u8 = 100;
/// How large code may be, in half points.
pub const CODES: RangeInclusive<u8> = 18..=48;
/// How large code is beside words of 14 points, and what they grow with it.
pub const CODE: f64 = 12.5;
const WORDS: f64 = 14.;
/// What the settings call the font of the Terminals, and code that is as
/// large as is usual beside the words.
const SAME: &str = "terminal";
const USUAL: &str = "automatic";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Looks {
    pub line: u8,
    pub contrast: u8,
    /// A family of fonts by its name; none is the one of the Terminals.
    pub font: Option<String>,
    /// In half points; none is as large as is usual beside the words.
    pub code: Option<u8>,
}

impl Default for Looks {
    fn default() -> Looks {
        Looks { line: LINE, contrast: CONTRAST, font: None, code: None }
    }
}

/// How large code is usually beside words so many points large, in half
/// points.
fn usual(words: u8) -> u8 {
    (CODE * 2. * f64::from(words) / WORDS).round() as u8
}

impl Looks {
    /// Takes what the settings say of one of `NAMES`.
    pub fn take(&mut self, name: &str, value: &str) -> Result<(), String> {
        let number = |by: f64| value.parse::<f64>().ok().map(|n| n * by).filter(|n| (n - n.round()).abs() < 1e-6 && (0. ..=255.).contains(n)).map(|n| n.round() as u8);
        match name {
            "chat-line-height" => {
                self.line = number(10.).filter(|n| LINES.contains(n)).ok_or_else(|| format!("chat-line-height is a number from {} to {} with one figure after its point, not {value:?}", tenths(*LINES.start()), tenths(*LINES.end())))?;
            }
            "chat-contrast" => {
                self.contrast = number(1.).filter(|n| CONTRASTS.contains(n)).ok_or_else(|| format!("chat-contrast is a whole number of percent from {} to {}, not {value:?}", CONTRASTS.start(), CONTRASTS.end()))?;
            }
            "chat-code-font" if value.eq_ignore_ascii_case(SAME) => self.font = None,
            "chat-code-font" => {
                crate::settings::monospaced(value).map_err(|why| why.replace("a Terminal's letters", "the letters of code"))?;
                self.font = Some(value.to_owned());
            }
            _ if value == USUAL => self.code = None,
            _ => {
                let (least, most) = (halves(*CODES.start()), halves(*CODES.end()));
                self.code = Some(number(2.).filter(|n| CODES.contains(n)).ok_or_else(|| format!("chat-code-size is {USUAL} or a size in points and half points from {least} to {most}, not {value:?}"))?);
            }
        }
        Ok(())
    }

    /// Leaves one as it is in `now`.
    pub fn keep(&mut self, name: &str, now: &Looks) {
        match name {
            "chat-line-height" => self.line = now.line,
            "chat-contrast" => self.contrast = now.contrast,
            "chat-code-font" => self.font.clone_from(&now.font),
            _ => self.code = now.code,
        }
    }

    /// How large code is beside words so many points large, in half points.
    pub fn code(&self, words: u8) -> u8 {
        self.code.unwrap_or_else(|| usual(words))
    }

    /// The settings' name for the font of code.
    pub fn font(&self) -> &str {
        self.font.as_deref().unwrap_or(SAME)
    }

    /// What the settings are to say for a step down or up from here: of the
    /// height of a line, of the contrast, of the size of code. As large as is
    /// usual beside the words, code grows with them again.
    pub fn stepped(&self, what: Reads, up: bool, words: u8) -> String {
        let step = |now: u8, by: u8, within: RangeInclusive<u8>| crate::between(if up { now.saturating_add(by) } else { now.saturating_sub(by) }, *within.start(), *within.end());
        match what {
            Reads::Line => tenths(step(self.line, 1, LINES)),
            Reads::Contrast => step(self.contrast, 10, CONTRASTS).to_string(),
            Reads::Font => self.font().to_owned(),
            Reads::Code => {
                let code = step(self.code(words), 1, CODES);
                if code == usual(words) { USUAL.to_owned() } else { halves(code) }
            }
        }
    }

    /// How one of them is said beside its row.
    pub fn said(&self, what: Reads, words: u8) -> String {
        match what {
            Reads::Line => tenths(self.line),
            Reads::Contrast => format!("{}%", self.contrast),
            Reads::Font => self.font.clone().unwrap_or_else(|| Reads::SAME.to_owned()),
            Reads::Code => halves(self.code(words)),
        }
    }
}

fn tenths(n: u8) -> String {
    format!("{}.{}", n / 10, n % 10)
}

/// A number of half points, in points.
fn halves(n: u8) -> String {
    if n.is_multiple_of(2) { (n / 2).to_string() } else { format!("{}.5", n / 2) }
}

impl fmt::Display for Looks {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if self.line != LINE {
            writeln!(f, "chat-line-height = {}", tenths(self.line))?;
        }
        if self.contrast != CONTRAST {
            writeln!(f, "chat-contrast = {}", self.contrast)?;
        }
        if let Some(font) = &self.font {
            writeln!(f, "chat-code-font = {font}")?;
        }
        if let Some(code) = self.code {
            writeln!(f, "chat-code-size = {}", halves(code))?;
        }
        Ok(())
    }
}

/// How far words stand out, in percent, and whether the system asks for more
/// of it.
type Stands = (u8, bool);

thread_local! {
    /// How far the words of the chats stand out, as the settings say.
    static STANDS: Cell<Stands> = const { Cell::new((CONTRAST, false)) };
    /// What the chats were drawn in last, and what that was made of: every
    /// frame asks for it.
    static MADE: Cell<Option<(Theme, Stands, Theme)>> = const { Cell::new(None) };
}

/// The words of the chats stand out so far from now on, in percent; `more`
/// is what the system asks for. Whether that is another than before.
pub fn set_contrast(percent: u8, more: bool) -> bool {
    STANDS.replace((percent, more)) != (percent, more)
}

/// `t` as the chats are drawn in it. Where the system asks for more contrast
/// they have the most there is, whatever the settings say.
pub fn themed(t: &Theme) -> Theme {
    let (percent, more) = STANDS.get();
    let by = if more { 1. } else { (f64::from(percent) - f64::from(CONTRAST)) / 50. };
    if by == 0. {
        return *t;
    }
    if let Some((_, _, made)) = MADE.get().filter(|(of, stands, _)| *stands == (percent, more) && of == t) {
        return made;
    }
    let made = if by < 0. { softer(t, -by) } else { sharper(t, by) };
    MADE.set(Some((*t, (percent, more), made)));
    made
}

/// How well what is said can be read at the least, however soft it is, what
/// stands beside it, and what only helps to tell two apart.
const SAID: f64 = 7.;
const READ: f64 = 4.5;
const SEEN: f64 = 3.;

/// The words nearer to what lies behind them, `by` 1 as near as is allowed:
/// each is as much of the way there as it is asked for, so that every step
/// is seen.
fn softer(t: &Theme, by: f64) -> Theme {
    // A card of the chat, and a box in it, are a little nearer to the words
    // than the ground is: what is read there is read on that, too.
    let ground = between(t.background, t.chrome.label, 0.06);
    let soft = |ink: Rgb, least: f64| {
        let least = least.min(contrast(ink, ground));
        let at = |part: u8| between(ink, t.background, f64::from(part) / 100.);
        let most = (0..=45).rev().find(|part| contrast(at(*part), ground) >= least).unwrap_or(0);
        between(ink, t.background, f64::from(most) / 100. * by)
    };
    let mut out = *t;
    out.chrome.label = soft(t.chrome.label, SAID);
    out.chrome.secondary = soft(t.chrome.secondary, READ);
    out.chrome.tertiary = soft(t.chrome.tertiary, SEEN);
    out
}

/// The words further from it, `by` 1 as far as there is.
fn sharper(t: &Theme, by: f64) -> Theme {
    let end = if t.is_dark() { [0xff; 3] } else { [0; 3] };
    let label = between(t.chrome.label, end, by);
    let mut out = *t;
    out.chrome.label = label;
    out.chrome.secondary = between(t.chrome.secondary, label, 0.6 * by);
    out.chrome.tertiary = between(t.chrome.tertiary, label, 0.5 * by);
    // What is told by its colour keeps that, as much of it as can be read so
    // well: links, code, what was printed.
    let ground = between(t.background, label, 0.06);
    let clear = |ink: Rgb, least: f64| if contrast(ink, ground) < 1.5 { ink } else { readable(ink, ground, label, least) };
    out.palette = t.palette.map(|ink| clear(ink, 3. + 3. * by));
    out.chrome.status = t.chrome.status.map(|ink| clear(ink, 3. + by));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::theme::{DARK, LIGHT, THEMES};

    fn take(name: &str, value: &str) -> Result<Looks, String> {
        let mut looks = Looks::default();
        looks.take(name, value).map(|()| looks)
    }

    #[test]
    fn what_the_settings_say_is_taken_and_said_again() {
        for (name, value) in [("chat-line-height", "1.3"), ("chat-line-height", "2.2"), ("chat-contrast", "50"), ("chat-contrast", "125"), ("chat-code-size", "9"), ("chat-code-size", "13.5"), ("chat-code-size", "24")] {
            let looks = take(name, value).unwrap_or_else(|why| panic!("{name} {value}: {why}"));
            assert_eq!(looks.to_string(), format!("{name} = {value}\n"));
            let mut kept = Looks::default();
            kept.keep(name, &looks);
            assert_eq!(kept, looks);
        }
        // What is as usual is not told: a file of before reads the same.
        for (name, value) in [("chat-line-height", "1.6"), ("chat-contrast", "100"), ("chat-code-font", "Terminal"), ("chat-code-size", "automatic")] {
            assert_eq!(take(name, value).map(|looks| looks.to_string()), Ok(String::new()), "{name}");
        }
        for (name, value, why) in [
            ("chat-line-height", "1.25", "chat-line-height is a number from 1.3 to 2.2 with one figure after its point, not \"1.25\""),
            ("chat-line-height", "3", "chat-line-height is a number from 1.3 to 2.2 with one figure after its point, not \"3\""),
            ("chat-contrast", "40", "chat-contrast is a whole number of percent from 50 to 150, not \"40\""),
            ("chat-code-size", "12.3", "chat-code-size is automatic or a size in points and half points from 9 to 24, not \"12.3\""),
            ("chat-code-size", "NaN", "chat-code-size is automatic or a size in points and half points from 9 to 24, not \"NaN\""),
            ("chat-code-font", "No Such Font At All", "no font called \"No Such Font At All\" on this computer"),
        ] {
            assert_eq!(take(name, value), Err(why.to_owned()));
        }
    }

    #[test]
    fn a_step_ends_at_the_last_and_code_as_large_as_usual_grows_with_the_words_again() {
        let mut looks = Looks::default();
        // At 14 points 12.5, at 18 points 16.
        assert_eq!([14, 18, 11, 20].map(|words| looks.said(Reads::Code, words)), ["12.5", "16", "10", "18"]);
        looks.take("chat-code-size", &looks.stepped(Reads::Code, true, 14)).unwrap();
        assert_eq!((looks.code, looks.said(Reads::Code, 18)), (Some(26), "13".to_owned()));
        assert_eq!(looks.stepped(Reads::Code, false, 14), "automatic");
        for (what, least, most) in [(Reads::Line, "1.3", "2.2"), (Reads::Contrast, "50", "150"), (Reads::Code, "9", "24")] {
            for (up, end) in [(false, least), (true, most)] {
                let mut looks = Looks::default();
                for _ in 0..40 {
                    looks.take(what.setting(), &looks.stepped(what, up, 14)).unwrap();
                }
                assert_eq!(looks.stepped(what, up, 14), end, "{what:?}");
            }
        }
        assert_eq!((looks.said(Reads::Line, 14), looks.said(Reads::Contrast, 14), looks.said(Reads::Font, 14)), ("1.6".to_owned(), "100%".to_owned(), "Same as Terminal".to_owned()));
        assert!(Reads::ALL.iter().all(|what| Reads::named(what.setting()) == Some(*what)));
    }

    /// However soft the words are they can be read, in every theme; and the
    /// sharper they are the better.
    #[test]
    fn words_can_be_read_at_every_contrast() {
        for theme in THEMES {
            let mut before = [0.; 3];
            for percent in (50..=150).step_by(10) {
                set_contrast(percent, false);
                let now = themed(&theme);
                let inks = [now.chrome.label, now.chrome.secondary, now.chrome.tertiary].map(|ink| contrast(ink, now.background));
                let was = [theme.chrome.label, theme.chrome.secondary, theme.chrome.tertiary].map(|ink| contrast(ink, theme.background));
                assert!(inks[0] >= SAID.min(was[0]) && inks[1] >= READ.min(was[1]) && inks[2] >= SEEN.min(was[2]), "{} {percent}: {inks:?}", theme.name);
                assert!(inks[0] > inks[1] && inks[1] >= inks[2], "{} {percent}: {inks:?}", theme.name);
                assert!(inks.iter().zip(before).all(|(now, before)| *now >= before - 0.05), "{} {percent}: {inks:?} after {before:?}", theme.name);
                before = inks;
                assert!(percent != 100 || now == theme);
                assert_eq!((now.background, now.name), (theme.background, theme.name));
            }
            // As the system asks for more: the most there is.
            let most = themed(&theme);
            set_contrast(50, true);
            assert_eq!(themed(&theme), most);
            assert!(before[0] >= 12. && before[1] >= 7., "{}: {before:?}", theme.name);
        }
        set_contrast(CONTRAST, false);
        assert_eq!((themed(&LIGHT), themed(&DARK)), (LIGHT, DARK));
    }
}

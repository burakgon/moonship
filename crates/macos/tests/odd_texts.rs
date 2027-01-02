//! Texts by chance through all that a window asks of CoreText. A window shows
//! what others wrote, files and programs and agents, and the one text that ends
//! it ends it at each start again, for it is still there.
#![cfg(target_os = "macos")]
use macos::font::Font;

/// How many, and which: `ODD_TEXTS=100000 ODD_SEED=7 cargo test -p macos --test odd_texts`.
fn asked(name: &str, otherwise: u64) -> u64 {
    std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(otherwise)
}

struct Dice(u64);

impl Dice {
    fn below(&mut self, most: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % most
    }

    /// Of one alphabet or kind of sign as often as of another, whatever their size.
    fn letter(&mut self) -> char {
        const KINDS: [(u32, u32); 26] = [
            (0x20, 0x7e), (0x20, 0x7e), (0x20, 0x7e), (0, 0x1f), (0x7f, 0xa0), (0x300, 0x36f), (0x590, 0x6ff), (0x900, 0xdff), (0xe00, 0x109f), (0x1100, 0x11ff), (0x1780, 0x18af),
            (0x1ab0, 0x1aff), (0x200b, 0x200f), (0x2028, 0x202e), (0x2060, 0x206f), (0x20d0, 0x20ff), (0x3000, 0x9fff), (0xac00, 0xd7ff), (0xe000, 0xf8ff), (0xfb00, 0xfeff), (0xfefc, 0xffff),
            (0x1f1e6, 0x1f1ff), (0x1f300, 0x1faff), (0xe0000, 0xe01ff), (0xf0000, 0x10ffff), (0, 0x10ffff),
        ];
        let (first, last) = KINDS[self.below(KINDS.len() as u64) as usize];
        loop {
            if let Some(letter) = char::from_u32(first + self.below(u64::from(last - first) + 1) as u32) {
                return letter;
            }
        }
    }

    fn text(&mut self) -> String {
        let most = [6, 6, 40, 40, 300, 4000][self.below(6) as usize];
        let begins = ["", "", "", "\u{feff}", "\u{feff}\u{feff}", "\u{fffe}"][self.below(6) as usize];
        let mut text = begins.to_owned();
        for _ in 0..self.below(most) {
            let letter = self.letter();
            let times = if self.below(12) == 0 { self.below(30) } else { 1 };
            text.extend(std::iter::repeat_n(letter, times as usize));
        }
        text
    }
}

#[test]
fn no_text_ends_the_window_that_measures_breaks_and_draws_it() {
    let (texts, mut dice) = (asked("ODD_TEXTS", 300), Dice(0x9e37_79b9_7f4a_7c15 ^ asked("ODD_SEED", 1).wrapping_mul(0x1234_5678_9abc_def1)));
    let fonts = [Font::monospaced(13.), Font::system(13., 0.), Font::figures(11., 0.4), Font::letter(15.)].map(Result::unwrap);
    for _ in 0..texts {
        let (text, font) = (dice.text(), &fonts[dice.below(4) as usize]);
        let line = font.line(&text).unwrap_or_else(|| panic!("no line of {text:?}"));
        let (wide, above, below) = line.bounds();
        assert!(wide.is_finite() && above.is_finite() && below.is_finite(), "{wide} {above} {below} {text:?}");
        let (width, height) = (wide.clamp(0., 900.) as usize + 2, 40);
        if line.has_color_glyphs() {
            line.draw_colored(width, height, 2., (1., 10.), [0.2, 0.4, 0.9]);
        } else {
            line.draw(width, height, 2., (1., 10.), false);
        }
        let room = [0., 0.5, 7., 40., 200., 700.][dice.below(6) as usize];
        let _ = line.truncated(room, font);
        let ends = font.line_ends(&text, room).unwrap_or_else(|| panic!("no lines in {room} of {text:?}"));
        assert_eq!(ends.last().copied().unwrap_or(0), text.len(), "in {room}: {text:?}");
        assert!(ends.is_sorted() && ends.iter().all(|&end| text.is_char_boundary(end)), "in {room}: {text:?}");
    }
}

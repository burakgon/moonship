//! How large the text of the chats is: 11 to 20 points, 14 at first, as the
//! settings keep it, and in this window as much larger or smaller as the
//! person made it since. All of a chat grows by one factor with it, its
//! column too, so that a line keeps its words.

use crate::app::glyphs::{Held, Size};
use crate::app::windows::Each;
use crate::settings::CHAT_TEXT_SIZES;
use std::cell::Cell;

thread_local! {
    /// The size the settings keep, in points.
    static KEPT: Cell<u8> = const { Cell::new(14) };
}
/// The size this window shows, in points, after the settings' that it is of.
static SIZES: Each<Cell<(u8, u8)>> = Each::new();

/// The size the settings keep, and the one this window shows. What it made
/// of a size that they no longer keep is gone with that.
fn sizes() -> (u8, u8) {
    let (kept, own) = (KEPT.get(), SIZES.get());
    if own.0 == kept { own } else { (kept, kept) }
}

/// The chats' text is `points` large, as the settings say. What a window
/// made of the size before goes with that.
pub fn set_text_size(points: u8) {
    KEPT.set(points);
    SIZES.set(sizes());
}

/// Makes the text of this window's chats larger or smaller `by` points, or
/// for nothing as large as the settings say. Whether it is another size
/// then: at the largest and the smallest it stays as it is.
pub fn zoom(by: i8) -> bool {
    let (kept, before) = sizes();
    let now = if by == 0 { kept } else { before.saturating_add_signed(by).clamp(*CHAT_TEXT_SIZES.start(), *CHAT_TEXT_SIZES.end()) };
    SIZES.set((kept, now));
    now != before
}

/// Text is measured and drawn as large as the chats' while this lives.
pub fn held() -> Held {
    Size::of(sizes().1).hold()
}

/// The scale a chat, or a field like its own, is laid out and drawn in where
/// the window's is `scale`. While the second lives, text is measured and
/// drawn as large as the chats'.
pub fn grown(scale: f64) -> (f64, Held) {
    let held = held();
    (scale * Size::now().by(), held)
}

/// For tests: the chats' text at a size until this is dropped, whatever
/// becomes of the test.
#[cfg(test)]
pub struct TextOf;

#[cfg(test)]
impl TextOf {
    pub fn points(points: u8) -> TextOf {
        set_text_size(points);
        TextOf
    }
}

#[cfg(test)]
impl Drop for TextOf {
    fn drop(&mut self) {
        KEPT.set(14);
        SIZES.set((14, 14));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{
        glyphs::Style,
        sidebar::{Rect, Shown},
        talk::{
            text::{self, Ink, Laid},
            view::Frame,
        },
        windows::{Own, enter},
    };

    #[test]
    fn a_windows_size_ends_at_the_least_and_the_most_and_goes_back_to_the_settings() {
        let _text = TextOf::points(18);
        let now = || SIZES.get().1;
        assert!(zoom(1) && zoom(1) && now() == 20);
        assert!(!zoom(1) && now() == 20);
        assert!(zoom(0) && now() == 18 && !zoom(0));
        assert!((0..7).all(|_| zoom(-1)) && now() == 11);
        assert!(!zoom(-1) && now() == 11);
        // Settings saved again with the same size leave the window's; another
        // is taken at once.
        set_text_size(18);
        assert_eq!(now(), 11);
        set_text_size(12);
        assert_eq!(now(), 12);
    }

    #[test]
    fn one_window_grows_its_text_alone() {
        let _text = TextOf::points(16);
        let (one, other) = (Own::default(), Own::default());
        let shown = || {
            [&one, &other].map(|window| {
                let _here = enter(window);
                sizes().1
            })
        };
        {
            let _here = enter(&one);
            assert!(zoom(1) && zoom(1));
        }
        assert_eq!(shown(), [18, 16]);
        // Another size in the settings is every window's, whichever of them
        // read it.
        {
            let _here = enter(&other);
            set_text_size(12);
        }
        assert_eq!(shown(), [12, 12]);
    }

    /// A Pane `width` points wide of a window at twice its points, its dock
    /// 100 points high; in a split, where `line` says so.
    fn frame(width: i32, line: bool) -> Frame {
        let part = Rect { x: 0, y: 0, width: width * 2, height: 1600 };
        let header = Rect { height: if line { 56 } else { 0 }, ..part };
        let (scale, _size) = grown(2.);
        Frame::of(&Shown { id: 1, header, notice: Rect::default(), room: part, part }, (2., scale), |_, _| 100., |_| 0.)
    }

    #[test]
    fn a_chat_grows_by_one_factor_and_the_line_at_its_top_stays_beside_the_others() {
        let points = |frame: &Frame| (f64::from(frame.column.width) / frame.scale).round();
        for line in [false, true] {
            let usual = frame(1200, line);
            assert_eq!((points(&usual), usual.column.width), (720., 1440));
            for (size, width) in [(11, 1131), (20, 2057)] {
                let _text = TextOf::points(size);
                let now = frame(1200, line);
                // As many of its own points wide, and so many more or fewer
                // of the window's.
                assert_eq!((points(&now), now.column.width), (720., width), "{size}");
                assert_eq!(now.dock.height, (264. * now.scale / 2.).round() as i32, "{size}");
                // The line at the top and the Pane's edge are the window's.
                assert_eq!((now.head, now.area), (usual.head, usual.area), "{size}");
                assert_eq!(now.feed.y, now.head.y + now.head.height, "{size}");
            }
        }
        // In a Pane as narrow as they come the column still stands in it.
        for size in [11, 14, 20] {
            let _text = TextOf::points(size);
            let now = frame(200, true);
            assert!(now.column.x > now.area.x && now.column.x + now.column.width < now.area.x + now.area.width, "{size}: {now:?}");
        }
    }

    const ANSWER: &str = "Boştaki kareler artık **hiçbir şeye** mal olmuyor: each pane keeps a `dirty` flag, set by the parser when a cell changes and cleared once the frame is on the screen, so that a window nothing happens in draws nothing at all. The bench reads the same three numbers before and after, and the slowest of them is now a tenth of what it was on the old path.";

    fn laid(room: f64) -> Laid {
        let _size = held();
        text::markdown(&format!("{ANSWER} {ANSWER}\n\n| Pane | Before | After |\n|---|---|---|\n| `src/render.rs` | 412 | 38 |\n\n```rust\nlet dirty = self.panes.iter().any(Pane::dirty);\n```"), false, room, Ink::Label)
    }

    #[test]
    fn a_line_keeps_its_words_at_every_size_and_stays_in_the_column() {
        let usual = laid(672.);
        for size in *CHAT_TEXT_SIZES.start()..=*CHAT_TEXT_SIZES.end() {
            let _text = TextOf::points(size);
            let now = laid(672.);
            // Letters stand a little closer the larger they are: a line in
            // ten may be saved or needed by that, no more.
            let (lines, before) = (now.lines.len() as i32, usual.lines.len() as i32);
            assert!((lines - before).abs() <= 1, "{size}: {lines} lines, {before} as usual");
            let _size = held();
            for run in now.lines.iter().filter(|line| line.pan == 0).flat_map(|line| line.runs.iter().map(move |run| (line.x + run.x, run))) {
                let (x, run) = run;
                assert!(x + run.width <= 672.5, "{size}: {} ends at {}", run.text, x + run.width);
                // Told as wide as it is drawn at this size.
                assert!((run.style.wide(&run.text) - run.width).abs() < 0.5, "{size}: {}", run.text);
            }
        }
        // What was measured at one size is not taken for another's.
        assert_eq!(text::wide(Style::Body, "Boştaki kareler"), Style::Body.wide("Boştaki kareler"));
    }
}

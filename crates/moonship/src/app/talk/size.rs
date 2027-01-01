//! How large the text of the chats is: 11 to 20 points, 14 at first, as the
//! settings keep it, and in this window as much larger or smaller as the
//! person made it since. All of a chat grows by one factor with it, its
//! column too, so that a line keeps its words.

use super::looks::{self, Looks};
use crate::app::glyphs::{Held, Size};
use crate::app::windows::Each;
use crate::settings::{CHAT_TEXT_SIZES, Settings};
use std::cell::Cell;

thread_local! {
    /// The size the settings keep, in points; and how else the chats read, as
    /// it is where the words have the usual size.
    static KEPT: Cell<u8> = const { Cell::new(14) };
    static READS: Cell<Size> = const { Cell::new(Size::USUAL) };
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

/// The chats read as the settings say: how large their words are and how high
/// their lines, and the font and the size of their code. A size of its own is
/// the code's whatever the words have, until a window grows both.
pub fn set_reading(settings: &Settings) {
    let words = settings.chat_text_size;
    set_text_size(words);
    let Looks { line, font, code, .. } = &settings.looks;
    let code = code.map_or(looks::CODE, |half| f64::from(half) / 2. * f64::from(Size::USUAL.points()) / f64::from(words));
    READS.set(Size::USUAL.lined(*line).coded(font.as_deref().unwrap_or(&settings.font), code));
}

/// Makes the text of this window's chats larger or smaller `by` points, or
/// for nothing as large as the settings say. Whether it is another size
/// then: at the largest and the smallest it stays as it is.
pub fn zoom(by: i8) -> bool {
    let (kept, before) = sizes();
    let now = if by == 0 { kept } else { crate::between(before.saturating_add_signed(by), *CHAT_TEXT_SIZES.start(), *CHAT_TEXT_SIZES.end()) };
    SIZES.set((kept, now));
    now != before
}

/// Text is measured and drawn as large as the chats' while this lives.
pub fn held() -> Held {
    READS.get().at(sizes().1).hold()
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

    /// The chats read as `looks` says beside words of so many points until
    /// this is dropped.
    struct Reads {
        _size: TextOf,
    }

    fn reading(words: u8, looks: &[(&str, &str)]) -> Reads {
        let mut settings = Settings { chat_text_size: words, ..Settings::default() };
        looks.iter().for_each(|(name, value)| settings.looks.take(name, value).unwrap());
        set_reading(&settings);
        Reads { _size: TextOf }
    }

    impl Drop for Reads {
        fn drop(&mut self) {
            READS.set(Size::USUAL);
        }
    }

    #[test]
    fn lines_are_as_high_as_the_settings_say_and_break_where_they_did() {
        let usual = laid(672.);
        for (line, times) in [("1.3", 13. / 16.), ("2.2", 22. / 16.)] {
            let _reads = reading(14, &[("chat-line-height", line)]);
            let now = laid(672.);
            assert_eq!(now.lines.len(), usual.lines.len(), "{line}");
            for (now, before) in now.lines.iter().zip(&usual.lines) {
                // To half a point.
                assert!((now.height - before.height * times).abs() <= 0.25 && now.runs.len() == before.runs.len(), "{line}: {} after {}", now.height, before.height);
            }
            assert!(now.lines.windows(2).all(|two| two[1].y >= two[0].y + two[0].height || two[1].y == two[0].y), "{line}: none over another");
        }
        assert_eq!(format!("{:?}", laid(672.)), format!("{usual:?}"));
    }

    #[test]
    fn code_has_a_size_of_its_own_and_as_large_as_usual_grows_with_the_words() {
        // How many of the window's points ten letters take, and a row of code.
        let of = |style: Style| {
            let _size = held();
            (style.wide("0000000000") * Size::now().by(), text::high_code(19.) * Size::now().by())
        };
        // A row is as high as so many halves of a point.
        // A letter's width is rounded to the screen's points on Linux.
        let near = |now: (f64, f64), then: (f64, f64)| assert!((now.0 / then.0 - 1.).abs() < 0.03 && (now.1 - then.1).abs() < 0.4, "{now:?} for {then:?}");
        let usual = [Style::Diff, Style::Printed, Style::Mono, Style::Body].map(of);
        let times = |k: usize, by: f64| (usual[k].0 * by, usual[k].1 * by);
        {
            // Beside larger words it is larger, too.
            let _reads = reading(18, &[]);
            near(of(Style::Diff), times(0, 18. / 14.));
            near(of(Style::Printed), times(1, 18. / 14.));
        }
        for words in [14, 18] {
            // Its own size is its own whatever the words have, and only of
            // what stands in lines of its own: code among words is as large
            // as those.
            let _reads = reading(words, &[("chat-code-size", "20")]);
            near(of(Style::Diff), times(0, 20. / 12.5));
            near(of(Style::Printed), times(1, 20. / 12.5));
            // Letters of words stand closer the larger they are.
            for (k, style, closer) in [(2, Style::Mono, 0.02), (3, Style::Body, 0.05)] {
                let grown = of(style).0 / (usual[k].0 * f64::from(words) / 14.);
                assert!((1. - closer..1.02).contains(&grown), "{style:?} beside words of {words}: {grown}");
            }
            // ⌘+ makes both larger.
            assert!(zoom(1));
            near(of(Style::Diff), times(0, 20. / 12.5 * f64::from(words + 1) / f64::from(words)));
        }
        near(of(Style::Diff), usual[0]);
    }

    /// Whatever stands in lines of code is as high as they are: an answer's
    /// code, what a command printed, what an edit changed and what is asked.
    #[test]
    fn every_box_of_code_grows_with_it() {
        use crate::app::talk::{feed, model::Conversation};
        use crate::chat::js::J;
        let mut conv = Conversation::default();
        conv.apply(&J::parse(r#"{"n":1,"set":[
            {"id":"r","kind":"step","at":1,"verb":"run","title":"Ran","what":"cargo test\ncargo bench","state":"done","exit":0,"out":"one\ntwo\nthree"},
            {"id":"e","kind":"step","at":2,"verb":"edit","title":"Edited","what":"a.rs","state":"done","diff":"--- a/a.rs\n+++ b/a.rs\n@@ -1,2 +1,2 @@\n one\n-two\n+2\n"},
            {"id":"x","kind":"text","at":3,"text":"```rust\nlet a = 1;\nlet b = 2;\n```"}]}"#).unwrap());
        let opened = feed::Opened { steps: ["r".to_owned(), "e".to_owned()].into(), ..Default::default() };
        let heights = || {
            let _size = held();
            let laid = feed::build(&conv, &mut feed::Cache::default(), &opened, 700., 0.);
            [("r", 1), ("e", 1), ("x", 0)].map(|(id, part)| laid.rows.iter().find(|row| row.id == id && row.part == part).unwrap_or_else(|| panic!("{id}")).height)
        };
        let usual = heights();
        let _reads = reading(14, &[("chat-code-size", "15")]);
        // Two rows were run and three printed, three are of the edit, and two
        // of the answer's: each a fifth higher, to half a point.
        let more: Vec<f64> = heights().iter().zip(usual).map(|(now, before)| now - before).collect();
        assert!(more.iter().zip([(5., 18.), (3., 19.), (2., 19.)]).all(|(now, (rows, high))| (now / rows - high * 0.2).abs() <= 0.25), "{more:?}");
    }
}

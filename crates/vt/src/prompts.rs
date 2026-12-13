//! Optional command navigation for viewers that see live OSC 133 markers.
//! Store just the row, never the command or its arguments.
use crate::Screen;
use std::collections::VecDeque;

const LIMIT: usize = 512;

#[derive(Default, Debug)]
pub(super) struct Prompts(Option<VecDeque<u64>>);

impl Prompts {
    pub(super) fn record(&mut self, row: u64) {
        let Some(rows) = &mut self.0 else { return };
        // A prompt may be redrawn in place, or after moving back up.
        while rows.back().is_some_and(|last| *last >= row) {
            rows.pop_back();
        }
        if rows.len() == LIMIT {
            rows.pop_front();
        }
        rows.push_back(row);
    }

    pub(super) fn offset(&mut self, by: u64) {
        if let Some(rows) = &mut self.0 {
            for row in rows {
                *row = row.saturating_add(by);
            }
        }
    }

    pub(super) fn forget_from(&mut self, first: u64) {
        if let Some(rows) = &mut self.0 {
            rows.truncate(rows.partition_point(|row| *row < first));
        }
    }
}

impl Screen {
    /// Track the last 512 prompt starts on the main screen. A snapshot
    /// carries rendered text, so it cannot reconstruct older prompt marks.
    pub fn track_prompts(&mut self) {
        self.grid.prompts.0.get_or_insert_default();
    }

    /// Carry row numbers through a replacement viewport on the same
    /// stream. Changing the width reflows text, invalidating the old rows.
    pub fn restore_prompt_rows(&mut self, previous: &Screen) {
        let end = self
            .history_total()
            .saturating_add(u64::from(self.size().1));
        let same_width = self.size().0 == previous.size().0;
        let Some(rows) = &mut self.grid.prompts.0 else {
            return;
        };
        rows.clear();
        if same_width && let Some(source) = &previous.grid.prompts.0 {
            rows.extend(source.iter().copied().take_while(|row| *row < end));
        }
    }

    /// The remote computer cleared its history.
    pub fn clear_prompt_rows(&mut self) {
        self.grid.prompts.forget_from(0);
    }

    /// The nearest prompt strictly before or after a numbered row. A
    /// viewer may keep no local history and fetch the actual rows from
    /// another computer. The caller checks the range still available.
    pub fn prompt_row(&self, from: u64, forward: bool) -> Option<u64> {
        let rows = self.grid.prompts.0.as_ref()?;
        let index = if forward {
            rows.partition_point(|row| *row <= from)
        } else {
            rows.partition_point(|row| *row < from).checked_sub(1)?
        };
        rows.get(index).copied()
    }
}

#[cfg(test)]
mod tests {
    use crate::Screen;

    const PROMPT: &[u8] = b"\x1b]133;A\x07";

    #[test]
    fn a_prompt_marks_its_own_row_even_in_one_large_read_or_across_reads() {
        let mut s = Screen::new(10, 3);
        s.track_prompts();
        s.feed(b"\x1b]133;A\x07first\r\nout\r\n\x1b]133;A;id=7\x1b\\second\r\n\x1b]13");
        s.feed(b"3;A\x07last");
        assert_eq!(s.prompt_row(1, false), Some(0));
        assert_eq!(s.prompt_row(0, true), Some(2));
        assert_eq!(s.prompt_row(2, true), Some(3));
        assert_eq!(s.prompt_row(2, false), Some(0));
        assert_eq!(s.prompt_row(0, false), None);
        assert_eq!(s.prompt_row(3, true), None);
        assert!(s.take_events().is_empty());
    }

    #[test]
    fn recording_is_opt_in_and_requires_a_main_screen_prompt_start() {
        let mut s = Screen::new(10, 3);
        s.feed(PROMPT);
        s.track_prompts();
        s.feed(b"\r\n\x1b]133;Abad\x07\x1b]133;B\x07\x1b]133;C\x07\x1b]133;D;0\x07");
        s.feed(b"\x1b[?1049h\x1b]133;A\x07\x1b[?1049l");
        assert_eq!(s.prompt_row(20, false), None);
        s.feed(PROMPT);
        s.feed(PROMPT);
        s.track_prompts();
        assert_eq!(s.prompt_row(20, false), Some(1));
        s.clear_history(true);
        assert_eq!(s.prompt_row(20, false), None);
    }

    #[test]
    fn retention_is_bounded_and_can_include_rows_kept_only_by_a_remote_host() {
        let mut s = Screen::new(10, 2);
        s.set_history_lines(0);
        s.track_prompts();
        for _ in 0..600 {
            s.feed(PROMPT);
            s.feed(PROMPT);
            s.feed(b"\r\n");
        }
        assert_eq!(s.history_len(), 0);
        assert_eq!(s.prompt_row(0, true), Some(88));
        assert_eq!(s.prompt_row(1000, false), Some(599));
        s.number_history_from(10_000);
        assert_eq!(s.prompt_row(0, true), Some(10_088));
        s.resize(8, 2);
        assert_eq!(s.prompt_row(0, true), None);
    }

    #[test]
    fn a_fresh_viewport_preserves_only_marks_with_the_same_row_numbers() {
        let mut old = Screen::new(10, 3);
        old.track_prompts();
        old.number_history_from(20);
        old.feed(b"\x1b]133;A\x07a\r\nb\r\n\x1b]133;A\x07c\r\nd");
        let mut new = Screen::new(10, 2);
        new.track_prompts();
        new.number_history_from(20);
        new.restore_prompt_rows(&old);
        assert_eq!(new.prompt_row(100, false), Some(20));
        new.clear_prompt_rows();
        assert_eq!(new.prompt_row(100, false), None);
        new.resize(8, 2);
        new.restore_prompt_rows(&old);
        assert_eq!(new.prompt_row(100, false), None);
    }

    #[test]
    fn a_repaint_or_reset_preserves_only_valid_earlier_marks() {
        let mut s = Screen::new(10, 3);
        s.track_prompts();
        s.feed(b"\x1b]133;A\x07a\r\nb\r\n\x1b]133;A\x07c\r\nd");
        s.feed(b"\x1b[1;1H\x1b]133;A\x07");
        assert_eq!(s.prompt_row(2, false), Some(1));
        assert_eq!(s.prompt_row(1, true), None);
        s.feed(b"\x1bc");
        assert_eq!(s.prompt_row(2, false), Some(0));
        s.feed(b"\x1b[3J");
        assert_eq!(s.prompt_row(2, false), None);
    }
}

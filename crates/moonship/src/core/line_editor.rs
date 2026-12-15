//! ZLE and Readline repaint a prompt after SIGWINCH using the physical
//! rows it occupied *before* the resize. The main screen has already
//! rewrapped the line. Reconcile just that first redraw so a wider
//! window cannot erase the output immediately above the prompt.

#[derive(Clone, Copy)]
pub(super) struct Repaint {
    old: Wraps,
    new: Wraps,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Wraps {
    above: usize,
    below: usize,
}

fn wraps(screen: &vt::Screen) -> Wraps {
    let cursor = screen.cursor().row;
    let wrapped = |&row: &usize| screen.line(row).last().is_some_and(vt::Cell::wrapped);
    Wraps {
        above: (0..cursor).rev().take_while(wrapped).count(),
        below: (cursor..usize::from(screen.size().1) - 1).take_while(wrapped).count(),
    }
}

impl Repaint {
    pub(super) fn resize(pending: &mut Option<Self>, screen: &mut vt::Screen, cols: u16, rows: u16) {
        let modes = screen.modes();
        if modes.alt_screen || !modes.bracketed_paste || screen.image_loading() {
            *pending = None;
            screen.resize(cols, rows);
            return;
        }
        // Several sizes may arrive before the shell paints even once.
        let old = pending.map_or_else(|| wraps(screen), |p| p.old);
        screen.resize(cols, rows);
        let new = wraps(screen);
        *pending = (old != new).then_some(Self { old, new });
    }

    /// Recognize the line editor's reset and clear at the start of the
    /// next output. Leave unrelated cursor movements and partial prefixes
    /// alone. This never writes to the PTY.
    pub(super) fn output(
        pending: &mut Option<Self>,
        shell: &str,
        screen: &vt::Screen,
        bytes: &[u8],
    ) -> Option<Vec<u8>> {
        let mut p = pending.take()?;
        // Readline may flush complete line advances separately before
        // clearing a draft edited in the middle. Pass those bytes through
        // immediately and count them on both sides of the resize.
        if shell == "bash" && p.old.below != 0 {
            // Readline can flush the return on its own before the
            // advances. It changes only the column, so let it through
            // and keep the row counts for the rest of the repaint.
            if bytes == b"\r" {
                *pending = Some(p);
                return None;
            }
            let lines = bytes
                .strip_prefix(b"\r")
                .filter(|s| s.starts_with(b"\r\n"))
                .unwrap_or(bytes);
            let n = lines.len() / 2;
            if n > 0 && n <= p.old.below && lines.chunks(2).all(|s| s == b"\r\n") {
                p.old.above += n;
                p.old.below -= n;
                p.new.above += n;
                p.new.below = p.new.below.saturating_sub(n);
                *pending = Some(p);
                return None;
            }
        }
        p.adjust(shell, screen, bytes)
    }

    fn adjust(self, shell: &str, screen: &vt::Screen, bytes: &[u8]) -> Option<Vec<u8>> {
        match shell {
            "zsh" if self.old.above != self.new.above => self.zle(bytes),
            "bash" => self.readline(screen, bytes),
            _ => None,
        }
    }

    fn zle(self, bytes: &[u8]) -> Option<Vec<u8>> {
        // ZLE uses a single parameterized movement for longer drafts.
        let rest = if self.old.above > 0 && !bytes.starts_with(b"\x1b[A") {
            bytes.strip_prefix(format!("\x1b[{}A", self.old.above).as_bytes())?
        } else {
            (0..self.old.above).try_fold(bytes, |s, _| s.strip_prefix(b"\x1b[A"))?
        };
        let reset = rest.strip_prefix(b"\r")?;
        if !reset
            .strip_prefix(b"\r")
            .unwrap_or(reset)
            .starts_with(b"\x1b[0m\x1b[27m\x1b[24m\x1b[J")
        {
            return None;
        }
        let mut adjusted = Vec::with_capacity(rest.len() + 8);
        if self.new.above != 0 {
            adjusted.extend_from_slice(format!("\x1b[{}A", self.new.above).as_bytes());
        }
        adjusted.extend_from_slice(rest);
        Some(adjusted)
    }

    fn readline(self, screen: &vt::Screen, bytes: &[u8]) -> Option<Vec<u8>> {
        // Readline goes to the last row, clears it, then clears one
        // row at a time on the way back to the beginning of the line.
        const CLEAR: &[u8] = b"\r\x1b[K\r";
        const UP: &[u8] = b"\x1b[A\x1b[K\r";
        let mut rest = bytes;
        if self.old.below > 0 {
            if rest.starts_with(b"\r\r\n") {
                rest = &rest[1..];
            }
            for _ in 0..self.old.below {
                rest = rest.strip_prefix(b"\r\n")?;
            }
        }
        rest = rest.strip_prefix(CLEAR)?;
        for _ in 0..self.old.above + self.old.below {
            rest = rest.strip_prefix(UP)?;
        }
        // Unlike ZLE's reset, this erase sequence is common. Require
        // the redraw to start with the existing prompt, allowing SGR.
        let row = screen.cursor().row.checked_sub(self.new.above)?;
        let prefix = screen.text_between((row, 0), (row, 15));
        if prefix.len() < 4 || !same_text(rest, prefix.as_bytes()) {
            return None;
        }
        let up = self.new.above + self.new.below;
        let mut adjusted = Vec::with_capacity(12 + up * UP.len() + rest.len());
        if self.new.below > 0 {
            adjusted.extend_from_slice(format!("\x1b[{}B", self.new.below).as_bytes());
        }
        adjusted.extend_from_slice(CLEAR);
        for _ in 0..up {
            adjusted.extend_from_slice(UP);
        }
        adjusted.extend_from_slice(rest);
        Some(adjusted)
    }
}

fn same_text(mut rest: &[u8], prefix: &[u8]) -> bool {
    // Ubuntu's interactive Bash sets the window title before the
    // colored prompt. Skip it for comparison only, never for display.
    if let Some(title) = rest.strip_prefix(b"\x1b]0;").or_else(|| rest.strip_prefix(b"\x1b]2;")) {
        let Some(end) = title.iter().position(|&c| c < b' ') else {
            return false;
        };
        let suffix = &title[end..];
        let Some(next) = suffix.strip_prefix(b"\x07").or_else(|| suffix.strip_prefix(b"\x1b\\")) else {
            return false;
        };
        rest = next;
    }
    for &expected in prefix {
        while let Some(sgr) = rest.strip_prefix(b"\x1b[") {
            let n = sgr
                .iter()
                .take_while(|b| b.is_ascii_digit() || matches!(b, b';' | b':'))
                .count();
            let Some(next) = sgr[n..].strip_prefix(b"m") else {
                return false;
            };
            rest = next;
        }
        let Some((&byte, next)) = rest.split_first() else {
            return false;
        };
        if byte != expected {
            return false;
        }
        rest = next;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const RESET: &[u8] = b"\r\r\x1b[0m\x1b[27m\x1b[24m\x1b[J";

    #[test]
    fn a_fast_drag_rebases_one_redraw_from_the_original_width() {
        let mut screen = vt::Screen::new(12, 10);
        screen.feed(b"\x1b[?2004hkept\r\nprompt: abcdefghijklmnopqrstuvwxyz0123456789");
        let mut pending = None;
        for width in [21, 48, 16, 32] {
            Repaint::resize(&mut pending, &mut screen, width, 10);
        }
        let p = pending.unwrap();
        assert_eq!((p.old.above, p.new.above), (3, 1));
        for movement in [b"\x1b[3A".as_slice(), b"\x1b[A\x1b[A\x1b[A"] {
            let bytes = [movement, RESET, b"prompt: text"].concat();
            let adjusted = p.zle(&bytes).unwrap();
            assert_eq!(adjusted, [b"\x1b[1A".as_slice(), RESET, b"prompt: text"].concat());
        }
        for movement in [b"\x1b[2A".as_slice(), b"\x1b[4A", b"other", b"", b"\x1b[3B"] {
            assert!(p.zle(&[movement, RESET].concat()).is_none());
        }
        assert!(p.zle(b"\x1b[3A\r\r\x1b[0m").is_none());
        assert!(p.zle(b"\x1b[3A\r\r\x1b[0m\x1b[1m").is_none());
    }

    #[test]
    fn readline_repaints_only_the_same_prompt_on_the_same_shell() {
        let mut screen = vt::Screen::new(40, 10);
        screen.feed(b"\x1b[?2004hkept\r\nlocal> echo hello");
        let mut pending = None;
        Repaint::resize(&mut pending, &mut screen, 12, 10);
        let p = pending.unwrap();
        let color = b"\r\x1b[K\r\x1b[35mlocal\x1b[m> echo hello";
        let other = b"\r\x1b[K\rSomething else";
        assert!(p.adjust("cat", &screen, color).is_none());
        assert!(p.adjust("zsh", &screen, color).is_none());
        assert!(p.adjust("bash", &screen, other).is_none());
        assert!(p.adjust("bash", &screen, b"\r\x1b[K\rlo").is_none());
        assert!(
            p.adjust("bash", &screen, b"\r\x1b[K\r\x1b[A\x1b[K\rlocal> echo hello")
                .is_none()
        );
        screen.feed(&p.adjust("bash", &screen, color).unwrap());
        assert_eq!(screen.text_between((0, 0), (2, 11)), "kept\nlocal> echo hello");
        screen.feed(b"\x1b[A\r\x1b[8C");
        let mut pending = None;
        Repaint::resize(&mut pending, &mut screen, 40, 10);
        let middle = b"\r\r\n\r\x1b[K\r\x1b[A\x1b[K\rlocal> echo hello";
        screen.feed(&pending.unwrap().adjust("bash", &screen, middle).unwrap());
        assert_eq!(screen.text_between((0, 0), (1, 39)), "kept\nlocal> echo hello");
    }

    #[test]
    fn the_readline_prompt_can_set_a_title_but_must_still_match() {
        let mut screen = vt::Screen::new(80, 10);
        screen.feed(b"\x1b[?2004hkept\r\nlocal> echo hello");
        let mut pending = None;
        Repaint::resize(&mut pending, &mut screen, 12, 10);
        let p = pending.unwrap();
        for title in [b"\x1b]0;account: ~\x07".as_slice(), b"\x1b]2;Orbit\x1b\\"] {
            let paint = [b"\r\x1b[K\r".as_slice(), title, b"\x1b[32mlocal\x1b[m> echo hello"].concat();
            let display = p.adjust("bash", &screen, &paint).unwrap();
            assert!(display.ends_with(&paint[5..]));
        }
        for bytes in [
            b"\x1b]0;account: ~\x07different".as_slice(),
            b"\x1b]0;incomplete",
            b"\x1b]52;c;\x07local> echo hello",
            b"\x1b[2Jlocal> echo hello",
        ] {
            assert!(!same_text(bytes, b"local> echo"));
        }
    }

    #[test]
    fn readline_may_reach_the_last_row_in_a_separate_write() {
        const ADVANCE: &[u8] = b"\r\r\n";
        const CLEAR: &[u8] = b"\r\x1b[K\r\x1b[A\x1b[K\r\x1b[A\x1b[K\rlocal> echo hello world again";
        let all = [ADVANCE, CLEAR].concat();
        for parts in [
            vec![all.as_slice()],
            vec![ADVANCE, CLEAR],
            vec![&all[..1], &all[1..]],
            vec![&all[..1], &ADVANCE[1..], CLEAR],
        ] {
            let mut screen = vt::Screen::new(12, 5);
            screen.feed(b"\x1b[?2004htop\r\nkept\r\nlocal> echo hello world again\x1b[A\r\x1b[8C");
            let mut pending = None;
            Repaint::resize(&mut pending, &mut screen, 40, 5);
            for chunk in parts {
                let adjusted = Repaint::output(&mut pending, "bash", &screen, chunk);
                screen.feed(adjusted.as_deref().unwrap_or(chunk));
            }
            assert_eq!(screen.rows().join(""), "topkeptlocal> echo hello world again");
            assert!(pending.is_none());
        }
    }

    #[test]
    fn ordinary_output_and_the_alternate_screen_need_no_adjustment() {
        for setup in [b"".as_slice(), b"\x1b[?2004h\x1b[?1049h", b"\x1b[?2004h\x1b[?2004l"] {
            let mut screen = vt::Screen::new(60, 10);
            screen.feed(setup);
            screen.feed(b"some long text that will span rows");
            let mut pending = None;
            Repaint::resize(&mut pending, &mut screen, 12, 10);
            assert!(pending.is_none());
            assert_eq!(screen.size(), (12, 10));
        }
    }
}

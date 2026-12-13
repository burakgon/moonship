//! Terminal URLs are cell ranges, not offsets into a flattened transcript.
//! Start with real VT wrap flags. Some tools also deliberately break long
//! addresses with CRLF, indentation or a box-drawing border.
use vt::Screen;

const LIMIT: usize = 8192;
const MAX_CELLS: usize = 128 * 1024;

#[derive(Default)]
struct Line {
    text: String,
    hit: Option<usize>,
    full: bool,
}

/// A tap can land on any row, including one continued across the top
/// or bottom of a scrollback viewport. The visible page owns its cells.
/// Only use adjacent rows from pages in the same numbered grid.
pub(super) fn with_context(
    screen: &Screen,
    row: usize,
    mut col: usize,
    older: Option<&Screen>,
    newer: Option<&Screen>,
) -> Option<String> {
    let (columns, rows) = screen.size();
    let n = usize::from(rows);
    if row >= n || col >= usize::from(columns) {
        return None;
    }
    if col > 0 && screen.line(row)[col].width() == 0 {
        col -= 1;
    }
    let cell = &screen.line(row)[col];
    if let Some(link) = screen.link(cell) {
        return (link.len() < LIMIT).then(|| link.to_owned());
    }
    if token(screen.text(cell)).is_empty() {
        return None;
    }
    let top = screen.history_total();
    let compatible = |other: &&Screen| {
        !screen.modes().alt_screen && !other.modes().alt_screen && other.size() == screen.size()
    };
    let before = older.filter(compatible).and_then(|page| {
        let count = top.checked_sub(page.history_total())?;
        (1..=u64::from(rows))
            .contains(&count)
            .then_some((page, count as usize))
    });
    let after = newer.filter(compatible).and_then(|page| {
        let count = page.history_total().checked_sub(top)?;
        (1..=u64::from(rows))
            .contains(&count)
            .then_some((page, count as usize))
    });
    let above = before.map_or(0, |(_, count)| count);
    let below = after.map_or(0, |(_, count)| count);
    let total = above + n + below;
    let tapped = above + row;
    let slice = |index: usize| {
        if let Some((page, _)) = before
            && index < above
        {
            return (page, index);
        }
        if let Some((page, _)) = after
            && index >= above + n
        {
            return (page, index - above - below);
        }
        (screen, index - above)
    };
    let reach = (MAX_CELLS / usize::from(columns) / 2).min(256);
    let mut lines = Vec::new();
    let mut line = Line::default();
    for y in tapped.saturating_sub(reach)..total.min(tapped + reach + 1) {
        let (page, index) = slice(y);
        let cells = page.line(index);
        let mut wrapped = cells.last()?.wrapped();
        // A snapshot can't express a wrap beyond its last row. The
        // overlapping row of the next snapshot can, but trust it only
        // when its cells still show the same text.
        if !wrapped
            && y + 1 == above + n
            && let Some((next, k)) = after
            && k < n
        {
            let edge = next.line(n - 1 - k);
            wrapped = edge.last()?.wrapped()
                && cells
                    .iter()
                    .zip(edge)
                    .all(|(a, b)| page.text(a) == next.text(b));
        }
        for (x, cell) in cells.iter().enumerate() {
            if cell.width() == 0 {
                continue;
            }
            let text = page.text(cell);
            if (tapped, col) == (y, x) {
                line.hit = Some(line.text.len());
            }
            if wrapped && x + 1 == cells.len() && text == " " && y + 1 < total {
                let (next, yn) = slice(y + 1);
                if next.line(yn)[0].width() == 2 {
                    continue;
                }
            }
            if page.link(cell).is_some() {
                line.text.push(' ');
            } else {
                line.text.push_str(text);
            }
        }
        if !wrapped {
            line.full = !line.text.ends_with(' ');
            lines.push(std::mem::take(&mut line));
        }
    }
    if !line.text.is_empty() {
        lines.push(line);
    }
    resolve(&lines)
}

fn border(c: char) -> bool {
    matches!(c, '│' | '┃' | '┆' | '┊' | '║' | '╎' | '▏' | '|')
}

fn token(text: &str) -> &str {
    let stop = text.find(|c: char| {
        c.is_whitespace()
            || c.is_control()
            || border(c)
            || matches!(c,'<'|'>'|'"'|'\\'|'`'|'“'|'”'|'‘'|'’'|'«'|'»'
            |'\u{200b}'..='\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
    });
    &text[..stop.unwrap_or(text.len())]
}

fn scheme(text: &str) -> Option<usize> {
    ["https://", "http://"]
        .into_iter()
        .find(|prefix| {
            text.as_bytes()
                .get(..prefix.len())
                .is_some_and(|s| s.eq_ignore_ascii_case(prefix.as_bytes()))
        })
        .map(str::len)
}

fn continues(url: &str, full: bool, rest: &str, indented: bool) -> bool {
    let next = token(rest);
    if next.is_empty() || scheme(next).is_some() || next.contains("://") {
        return false;
    }
    let trailing = rest[next.len()..].trim_start();
    let clean = trailing.is_empty() || trailing.starts_with(border);
    let split_escape = url
        .rsplit_once('%')
        .is_some_and(|(_, end)| end.len() < 2 && end.bytes().all(|v| v.is_ascii_hexdigit()));
    if !clean || next.contains('@') && next.ends_with(['$', '%', '>']) {
        return false;
    }
    if split_escape || next.starts_with(['?', '&', '#', '=', '%']) && next.len() > 1 {
        return true;
    }
    if url.ends_with([')', ']', '!', ';', ',', '\'']) || next == "#" {
        return false;
    }
    if next.starts_with(['$', ':', '+']) && !full {
        return false;
    }
    let structured = next.contains(['/', '?', '&', '#', '=']);
    // A bare word on a new line after a trailing slash is just as
    // often a status message. Require a layout or syntax cue.
    full || url.ends_with(['?', '&', '=', '#', '-', '_', '~'])
        || next.starts_with('/')
        || url.ends_with('/') && (indented || structured || next.contains(['.', '-', '_']))
        || indented && structured
}

fn trim(text: &str) -> &str {
    let balance = |left: u8, right: u8| {
        text.bytes().fold(0_i32, |n, b| {
            n + i32::from(b == right) - i32::from(b == left)
        })
    };
    let mut brackets = [
        balance(b'(', b')'),
        balance(b'[', b']'),
        balance(b'{', b'}'),
    ];
    let mut url = text;
    while let Some(last) = url.chars().next_back() {
        if let Some(index) = [')', ']', '}'].iter().position(|c| *c == last) {
            if brackets[index] <= 0 {
                break;
            }
            brackets[index] -= 1;
        } else if !matches!(
            last,
            '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '。' | '，' | '！' | '？'
        ) {
            break;
        }
        url = &url[..url.len() - last.len_utf8()];
    }
    url
}

fn resolve(lines: &[Line]) -> Option<String> {
    for (first, line) in lines.iter().enumerate() {
        for (start, _) in line.text.match_indices(['h', 'H']) {
            if line.text[..start]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric())
            {
                continue;
            }
            let Some(prefix) = scheme(&line.text[start..]) else {
                continue;
            };
            let mut url = String::new();
            let mut tap = None;
            let mut full = false;
            for (index, part) in lines.iter().enumerate().skip(first) {
                let piece = if index == first {
                    &part.text[start..]
                } else {
                    let next = part
                        .text
                        .trim_start_matches(|c: char| border(c) || c.is_whitespace());
                    if !continues(&url, full, next, next.len() != part.text.len()) {
                        break;
                    }
                    next
                };
                let offset = part.text.len() - piece.len();
                let segment = token(piece);
                if segment.is_empty() || url.len() + segment.len() >= LIMIT {
                    return None;
                }
                if let Some(cell) = part
                    .hit
                    .filter(|n| (offset..offset + segment.len()).contains(n))
                {
                    tap = Some(url.len() + (cell - offset));
                }
                url.push_str(segment);
                let tail = piece[segment.len()..].trim();
                if !tail.is_empty() && !tail.chars().all(border) {
                    break;
                }
                full = part.full && tail.is_empty();
            }
            let Some(place) = tap else { continue };
            let url = trim(&url);
            let authority = url.get(prefix..)?.split(['/', '?', '#']).next()?;
            if place < url.len() && !authority.is_empty() && !authority.contains('@') {
                return Some(url.to_owned());
            }
        }
        if line.hit.is_some() {
            break;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(text: &str, cols: u16, row: usize, col: usize) -> Option<String> {
        let mut screen = Screen::new(cols, 16);
        screen.feed(text.as_bytes());
        with_context(&screen, row, col, None, None)
    }

    #[test]
    fn auto_wraps_including_scheme_and_the_two_halves_of_a_wide_character() {
        let url = "https://example.com/日本/üç?q=a%2Fb&v=9#read";
        let line = format!("go {url}.");
        for row in 0..5 {
            assert_eq!(
                link(&line, 11, row, if row == 4 { 2 } else { 3 }),
                Some(url.to_owned()),
                "row {row}"
            );
        }
        // The cluster starts in column 1 of the second row.
        for col in [1, 2] {
            assert_eq!(
                link("https://xy/界/end", 10, 1, col).as_deref(),
                Some("https://xy/界/end")
            );
        }
        // A wide glyph which can't fit leaves a spacer, not a URL delimiter.
        assert_eq!(
            link("https://x/界/end", 11, 1, 0).as_deref(),
            Some("https://x/界/end")
        );
        assert_eq!(
            link("go HTTPS://[::1]:8080/a", 6, 2, 2).as_deref(),
            Some("HTTPS://[::1]:8080/a")
        );
    }

    #[test]
    fn hard_breaks_and_padded_terminal_columns_work_on_all_fragments() {
        let text =
            "  https://example.org/area/11/reports/\r\n  weekly?week=w12&team=orange\r\n  #plan.";
        let url = "https://example.org/area/11/reports/weekly?week=w12&team=orange#plan";
        for (r, c) in [(0, 2), (0, 17), (1, 2), (1, 18), (2, 6)] {
            assert_eq!(link(text, 72, r, c).as_deref(), Some(url));
        }
        for (r, c) in [(0, 0), (1, 0), (2, 7), (1, 49)] {
            assert!(link(text, 72, r, c).is_none());
        }
        let marked = "│ See (https://host.dev/foo_(bar)/  │\r\n│     path?next=%2Fhome&            │\r\n│     tab=2#item).                 │";
        for (r, c) in [(0, 9), (1, 8), (2, 10)] {
            assert_eq!(
                link(marked, 56, r, c).as_deref(),
                Some("https://host.dev/foo_(bar)/path?next=%2Fhome&tab=2#item")
            );
        }
        let full = "https://test.dev/abcdefg\r\nhijklm";
        assert_eq!(
            link(full, 24, 1, 3).as_deref(),
            Some("https://test.dev/abcdefghijklm")
        );
        let encoded = "https://host/a?x=%2\r\nFdocs&lang=tr";
        assert_eq!(
            link(encoded, 53, 1, 1).as_deref(),
            Some("https://host/a?x=%2Fdocs&lang=tr")
        );
    }

    #[test]
    fn never_swallow_the_next_command_or_an_independent_url() {
        let line = "https://a.test/\r\nhttps://b.test/\r\n$ echo hello";
        assert_eq!(link(line, 40, 0, 9).as_deref(), Some("https://a.test/"));
        assert_eq!(link(line, 40, 1, 9).as_deref(), Some("https://b.test/"));
        assert_eq!(link(line, 40, 2, 4), None);
        let text = "日本 <https://example.com/x> ok";
        assert_eq!(
            link(text, 60, 0, 9).as_deref(),
            Some("https://example.com/x")
        );
        assert_eq!(link(text, 60, 0, 27), None);
        for tail in [
            "\r\nNext command: build",
            "\r\n\r\n  /other",
            "\r\nReview changes",
            "\r\n  git status",
        ] {
            let text = format!("https://example.org/item{tail}");
            assert_eq!(
                link(&text, 60, 0, 10).as_deref(),
                Some("https://example.org/item")
            );
            assert_eq!(link(&text, 60, 1, 2), None);
        }
        for invalid in [
            "xhttps://example.com",
            "file:///tmp",
            "https://",
            "https:// foo",
            "www.test",
            "ssh://mac",
        ] {
            assert_eq!(link(invalid, 60, 0, 3), None);
        }
    }

    #[test]
    fn page_seams_preserve_wrapping_without_replacing_visible_cells() {
        let width = 14;
        let mut live = Screen::new(width, 3);
        let url = "https://a.example/a/b/file?part=main%20view&ok=1#home";
        live.feed(format!("\r\n{url}\r\n\r\n").as_bytes());
        let page = |first: u64| {
            let mut s = Screen::new(width, 3);
            s.number_history_from(first);
            s.feed(&live.viewport(first));
            s
        };
        let first = page(0);
        let second = page(2);
        let last = page(4);
        for (row, col) in [(1, 1), (2, 9)] {
            assert_eq!(
                with_context(&first, row, col, None, Some(&second)).as_deref(),
                Some(url)
            );
        }
        for (row, col) in [(0, 0), (1, 5), (2, 2)] {
            assert_eq!(
                with_context(&second, row, col, Some(&first), Some(&last)).as_deref(),
                Some(url)
            );
        }
        let mut older = Screen::new(width, 3);
        older.feed(b"https://b.dev/");
        assert_eq!(with_context(&last, 0, 1, Some(&older), None), None);
    }

    #[test]
    fn messages_and_prompts_do_not_extend_a_url() {
        let url = "https://example.org/item/";
        for tail in [
            "Done",
            "  Next action",
            "$",
            "  # build",
            "user@host:~/src$ ls",
            "  |",
            "  ➜  repo",
        ] {
            let text = format!("{url}\r\n{tail}");
            assert_eq!(link(&text, 50, 0, 8).as_deref(), Some(url), "{tail}");
        }
        let first = "https://a.ex/first";
        let text = format!("{first}\r\n  /usr/bin/git status");
        assert_eq!(link(&text, 50, 0, 6).as_deref(), Some(first));
    }

    #[test]
    fn explicit_hyperlinks_take_priority_over_the_visible_label() {
        let text = "\x1b]8;;https://actual.test/a#b\x1b\\https://shown.test/\x1b]8;;\x1b\\";
        assert_eq!(
            link(text, 11, 1, 1).as_deref(),
            Some("https://actual.test/a#b")
        );
        assert!(link("a", 10, 44, 0).is_none());
    }
}

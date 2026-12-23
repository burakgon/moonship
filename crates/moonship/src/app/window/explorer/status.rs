//! Status badges are an optional second answer. A slow Git status must
//! never block opening a directory or selecting a file.
use super::*;
use crate::review;
use std::cmp::Ordering;

pub(super) type Changes = HashMap<String, Badge>;

#[derive(Clone, Copy, Default)]
pub(super) struct Badge {
    index: Option<char>,
    working: Option<char>,
}
impl Badge {
    pub fn label(self) -> String {
        self.index.into_iter().chain(self.working).collect()
    }
    pub fn draw(self, p: &mut Paint<'_, '_>, r: Rect, t: &Theme) {
        let code = self.working.or(self.index).unwrap_or(' ');
        let foreground = match (code, t.is_dark()) {
            ('U' | 'D', _) => t.chrome.status[4],
            ('?' | 'A', true) => [114, 209, 169],
            ('?' | 'A', false) => [19, 115, 68],
            (_, true) => [241, 184, 112],
            (_, false) => [143, 82, 20],
        };
        p.text(r, &self.label(), Style::Code, Align::Center, foreground);
    }
}

pub(super) fn read(source: &Source, root: &str) -> Option<Changes> {
    let c = &source.computer;
    if c.retired() || c.stale() {
        return None;
    }
    let at = &source.at;
    let request = at.workspace.as_deref().and_then(review::Call::workspace).unwrap_or_else(|| review::Call::list(at.terminal, &at.folder));
    let review::Answer::Files(list) = review::run(c.stream(false).ok()?, c.remote(), request).ok()? else {
        return None;
    };
    if list.root != root {
        return None;
    }
    let mut status = Changes::new();
    for file in list.files {
        let badge = status.entry(file.path).or_default();
        if file.staged {
            badge.index = Some(file.status);
        } else {
            badge.working = Some(file.status);
        }
    }
    Some(status)
}

// Keep the host's byte-sorted path catalog unchanged. Only sibling
// rows are displayed in human order. Numbers need not fit into a u64.
pub(super) fn natural(a: &str, b: &str) -> Ordering {
    let (mut left, mut right) = (a.as_bytes(), b.as_bytes());
    while let (Some(&x), Some(&y)) = (left.first(), right.first()) {
        if x.is_ascii_digit() && y.is_ascii_digit() {
            let n = left.iter().take_while(|c| c.is_ascii_digit()).count();
            let m = right.iter().take_while(|c| c.is_ascii_digit()).count();
            let lhs = &left[..n];
            let rhs = &right[..m];
            let l = &lhs[lhs.iter().take_while(|&&v| v == b'0').count()..];
            let r = &rhs[rhs.iter().take_while(|&&v| v == b'0').count()..];
            let order = l.len().cmp(&r.len()).then_with(|| l.cmp(r)).then(n.cmp(&m));
            if order != Ordering::Equal {
                return order;
            }
            left = &left[n..];
            right = &right[m..];
        } else {
            let order = x.to_ascii_lowercase().cmp(&y.to_ascii_lowercase());
            if order != Ordering::Equal {
                return order;
            }
            left = &left[1..];
            right = &right[1..];
        }
    }
    left.len().cmp(&right.len()).then_with(|| a.cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numeric_order_has_no_integer_limit_or_case_ties() {
        let mut files = [
            "src010",
            "Src11",
            "src10",
            "src99999999999999999999999",
            "src03",
            "Src3",
            "src3",
        ];
        files.sort_by(|a, b| natural(a, b));
        assert_eq!(
            files,
            [
                "Src3",
                "src3",
                "src03",
                "src10",
                "src010",
                "Src11",
                "src99999999999999999999999"
            ]
        );
    }
}

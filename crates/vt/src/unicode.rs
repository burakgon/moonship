//! What Unicode says about a code point that the screen needs: how many
//! columns it takes, and how it joins the code points around it into
//! grapheme clusters. The data is generated from one version of Unicode.

use crate::unicode_data::RUNS;

/// The properties of a code point, as the generated table packs them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Props(u32);

impl Props {
    /// Columns taken by a cluster this code point starts.
    pub(crate) fn width(self) -> usize {
        (self.0 & 3) as usize
    }
}

/// The properties of `c`, found in the run of code points that holds it.
pub(crate) fn props(c: char) -> Props {
    let key = u32::from(c) << 10 | 0x3ff;
    let run = RUNS.partition_point(|&run| run <= key) - 1;
    Props(RUNS[run] & 0x3ff)
}

/// Columns taken by a cluster `c` starts: 2 for wide characters, 0 for
/// code points that only extend a cluster or show nothing, else 1.
pub(crate) fn width(c: char) -> usize {
    match c {
        ' '..='~' => 1,
        _ => props(c).width(),
    }
}

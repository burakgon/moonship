//! What Unicode says about a code point that the screen needs: how many
//! columns it takes, and how it joins the code points around it into
//! grapheme clusters, as Unicode Standard Annex #29 says for extended
//! grapheme clusters. The data is generated from one version of Unicode.

use crate::unicode_data::{BLOCKS, PAGES, PROPERTIES};

/// The properties of a code point, as the generated table packs them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Props(u32);

/// A code point's Grapheme_Cluster_Break, in the generated table's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Other,
    Cr,
    Lf,
    Control,
    Extend,
    Zwj,
    Regional,
    Prepend,
    SpacingMark,
    L,
    V,
    T,
    Lv,
    Lvt,
}

const KINDS: [Kind; 14] = [
    Kind::Other,
    Kind::Cr,
    Kind::Lf,
    Kind::Control,
    Kind::Extend,
    Kind::Zwj,
    Kind::Regional,
    Kind::Prepend,
    Kind::SpacingMark,
    Kind::L,
    Kind::V,
    Kind::T,
    Kind::Lv,
    Kind::Lvt,
];

/// A code point's Indic_Conjunct_Break, in the generated table's order.
const LINKER: u32 = 1;
const CONSONANT: u32 = 2;
const CONJUNCT_EXTEND: u32 = 3;

impl Props {
    /// Columns taken by a cluster this code point starts.
    fn width(self) -> usize {
        (self.0 & 3) as usize
    }

    fn kind(self) -> Kind {
        KINDS.get((self.0 >> 2 & 15) as usize).copied().unwrap_or(Kind::Other)
    }

    fn pictographic(self) -> bool {
        self.0 >> 6 & 1 == 1
    }

    fn conjunct(self) -> u32 {
        self.0 >> 7 & 3
    }

    /// Whether U+FE0F after it asks for an emoji, two columns wide.
    fn has_emoji_variation(self) -> bool {
        self.0 >> 9 & 1 == 1
    }

    fn symbol(self) -> bool {
        self.0 >> 10 & 1 == 1
    }
}

/// A fixed number of lookups even when alternating between scripts.
#[inline]
const fn props(c: char) -> Props {
    let c = c as usize;
    let block = BLOCKS[c >> 9] as usize;
    let page = PAGES[block * 32 + ((c >> 4) & 31)] as usize;
    Props(PROPERTIES[page * 16 + (c & 15)] as u32)
}

/// The first two bytes of a three-byte character identify 64 code points. In
/// the CJK and box-drawing ranges all 64 stand alone at the same width.
/// Zero sends mixed blocks, overlong encodings and surrogates to the
/// regular decoder.
const PREFIX_WIDTH: [u8; 1024] = {
    let mut widths = [0; 1024];
    let mut first = 0x800;
    while first <= 0xffff {
        let mut offset = 0;
        let mut width = 0;
        while offset < 64 {
            let Some(c) = char::from_u32(first + offset) else { break };
            // Low six bits are width and Grapheme_Cluster_Break (Other = 0).
            let next = (props(c).0 & 63) as u8;
            if (next != 1 && next != 2) || (offset != 0 && next != width) {
                break;
            }
            width = next;
            offset += 1;
        }
        if offset == 64 {
            widths[first as usize >> 6] = width;
        }
        first += 64;
    }
    widths
};

#[inline]
pub(crate) fn triple_width([a, b, c]: [u8; 3]) -> usize {
    if a & 0xf0 == 0xe0 && b & 0xc0 == 0x80 && c & 0xc0 == 0x80 {
        PREFIX_WIDTH[usize::from(a & 15) << 6 | usize::from(b & 63)] as usize
    } else {
        0
    }
}

/// Whether `c` is a symbol (of mathematics, currency, a modifier or any
/// other) or a character of private use, such as an icon: one drawn wider
/// than its cell may go on into a blank after it, where a letter keeps to
/// its cell so that a word's letters keep one size.
pub fn is_symbol(c: char) -> bool {
    props(c).symbol()
}

/// Columns taken by a cluster `c` starts: 2 for wide characters, 0 for
/// code points that only extend a cluster or show nothing, else 1.
pub(crate) fn width(c: char) -> usize {
    match c {
        ' '..='~' => 1,
        _ => props(c).width(),
    }
}

/// A two- or three-byte character that takes its own columns among
/// others like it. Two adjacent Other characters always break apart.
/// Incomplete input and anything more complex go to the full decoder.
#[inline]
pub(crate) fn simple(bytes: &[u8]) -> Option<(char, usize)> {
    let code = match *bytes {
        [a @ 0xc2..=0xdf, b @ 0x80..=0xbf, ..] =>
            u32::from(a & 31) << 6 | u32::from(b & 63),
        [a @ 0xe0..=0xef, b @ 0x80..=0xbf, c @ 0x80..=0xbf, ..] => {
            let code = u32::from(a & 15) << 12 | u32::from(b & 63) << 6 | u32::from(c & 63);
            if code < 0x800 {
                return None; // Overlong.
            }
            code
        }
        _ => return None,
    };
    let c = char::from_u32(code)?; // Also rules out surrogates.
    let p = props(c);
    (p.kind() == Kind::Other && p.width() > 0).then(|| (c, p.width()))
}

/// Width of a line that would survive printing and encoding unchanged.
/// A mark at the start, an invisible character or a cluster exceeding
/// the cell limit would lose bytes. A Prepend could make a trailing
/// space part of a cluster instead of a blank. Also return the span
/// covering all clusters too long to fit inline in a cell.
pub(crate) fn plain_width(text: &str) -> Option<(usize, std::ops::Range<usize>)> {
    let mut cluster = Cluster::default();
    let mut width = Width::default();
    let (mut cols, mut len) = (0, 0);
    let (mut first, mut end, mut start) = (usize::MAX, 0, 0);
    for (at, c) in text.char_indices() {
        let p = props(c);
        if cluster.starts(p) {
            if at - start > 4 {
                first = first.min(start);
                end = at;
            }
            start = at;
            if p.width() == 0 || p.kind() == Kind::Prepend {
                return None;
            }
            cols += width.cols;
            width = Width::default();
            len = 0;
        }
        len += 1;
        if len > crate::CLUSTER_MAX {
            return None;
        }
        width.push(c, p);
    }
    if text.len() - start > 4 {
        first = first.min(start);
        end = text.len();
    }
    Some((cols + width.cols, first.min(end)..end))
}

#[derive(Default)]
struct Width {
    cols: usize,
    regional: bool,
    variation: bool,
}

impl Width {
    fn push(&mut self, c: char, p: Props) {
        let regional = p.kind() == Kind::Regional;
        if (regional && self.regional) || (c == '\u{fe0f}' && self.variation) {
            self.cols = 2;
        } else {
            self.cols = self.cols.max(p.width());
        }
        self.regional |= regional;
        self.variation = p.has_emoji_variation();
    }
}

/// Columns a cluster takes: those of its widest code point, or 2 for a
/// pair of regional indicators, a flag, and for a code point that U+FE0F
/// turns into an emoji.
pub fn cluster_width(text: &str) -> usize {
    let mut width = Width::default();
    for c in text.chars() {
        width.push(c, props(c));
    }
    width.cols
}

/// Whether `c` joins the cluster `text` rather than starting another.
pub(crate) fn joins(text: &str, c: char) -> bool {
    // Only a Prepend character holds on to an ASCII one after it, and none
    // is ASCII itself.
    if c.is_ascii() && text.as_bytes().last().is_some_and(u8::is_ascii) {
        return false;
    }
    // Most code points decide by the last one before them alone: a mark
    // joins any cluster on a screen, none of which ends in a control, and a
    // letter or symbol that is neither pictographic nor a consonant joins
    // only a Prepend character.
    let (p, last) = (props(c), text.chars().next_back().map(props));
    match (p.kind(), last.map(Props::kind)) {
        (Kind::Extend | Kind::Zwj | Kind::SpacingMark, Some(_)) => return true,
        (Kind::Other, Some(last)) if !p.pictographic() && p.conjunct() != CONSONANT => return last == Kind::Prepend,
        _ => {}
    }
    let mut cluster = Cluster::default();
    for c in text.chars() {
        cluster.starts(props(c));
    }
    !cluster.starts(p)
}

/// What of a cluster so far decides whether the next code point joins it.
#[derive(Debug, Clone, Copy, Default)]
struct Cluster {
    last: Option<Kind>,
    /// An odd number of regional indicators ends the text so far.
    regional_odd: bool,
    emoji: Emoji,
    conjunct: Conjunct,
}

/// How far the text so far is into an emoji ZWJ sequence (rule GB11).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Emoji {
    #[default]
    None,
    /// An Extended_Pictographic code point, then any Extend.
    Pictographic,
    /// And then a zero width joiner.
    Joined,
}

/// Whether the text so far ends in a conjunct linker, then any
/// extenders: a consonant after it joins it (rule GB9c).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Conjunct {
    #[default]
    None,
    Linked,
}

impl Cluster {
    /// Takes a code point in and tells whether a cluster starts with it.
    #[inline]
    fn starts(&mut self, p: Props) -> bool {
        use Kind::*;
        // Ordinary letters and punctuation can only attach to a Prepend.
        // They also end all three kinds of context the next break needs.
        if p.kind() == Other && !p.pictographic() && p.conjunct() == 0 {
            let starts = self.last != Some(Prepend);
            *self = Self { last: Some(Other), ..Self::default() };
            return starts;
        }
        let next = p.kind();
        let starts = match (self.last, next) {
            (None, _) => true,
            (Some(Cr), Lf) => false,
            (Some(Control | Cr | Lf), _) | (_, Control | Cr | Lf) => true,
            (Some(L), L | V | Lv | Lvt) => false,
            (Some(Lv | V), V | T) => false,
            (Some(Lvt | T), T) => false,
            (_, Extend | Zwj | SpacingMark) => false,
            (Some(Prepend), _) => false,
            _ if self.conjunct == Conjunct::Linked && p.conjunct() == CONSONANT => false,
            (Some(Zwj), _) if self.emoji == Emoji::Joined && p.pictographic() => false,
            (Some(Regional), Regional) => !self.regional_odd,
            _ => true,
        };
        self.regional_odd = next == Regional && !self.regional_odd;
        self.emoji = match (next, self.emoji) {
            _ if p.pictographic() => Emoji::Pictographic,
            (Extend, Emoji::Pictographic) => Emoji::Pictographic,
            (Zwj, Emoji::Pictographic) => Emoji::Joined,
            _ => Emoji::None,
        };
        self.conjunct = match (p.conjunct(), self.conjunct) {
            (LINKER, _) => Conjunct::Linked,
            (CONJUNCT_EXTEND, kept) => kept,
            _ => Conjunct::None,
        };
        self.last = Some(next);
        starts
    }
}

/// The grapheme clusters of `text`, in order.
pub fn graphemes(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        let mut chars = rest.char_indices();
        let (_, first) = chars.next()?;
        let mut cluster = Cluster::default();
        cluster.starts(props(first));
        let end = chars.find(|&(_, c)| cluster.starts(props(c))).map_or(rest.len(), |(at, _)| at);
        let (taken, left) = rest.split_at(end);
        rest = left;
        Some(taken)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_prefix_taken_by_the_shortcuts_is_valid_utf8_of_the_right_width() {
        // Include overlong encodings, surrogates, bad continuations and
        // bytes whose high bits alone resemble a three-byte character.
        for prefix in 0..1u32 << 24 {
            let [_, a, b, c] = prefix.to_be_bytes();
            let bytes = [a, b, c];
            let ordinary = simple(&bytes);
            if let Some((ch, width)) = ordinary {
                assert_eq!(ch.encode_utf8(&mut [0; 4]).as_bytes(), &bytes[..ch.len_utf8()]);
                assert_eq!(props(ch).kind(), Kind::Other);
                assert_eq!(props(ch).width(), width);
                assert!(width > 0);
            }
            let width = triple_width(bytes);
            if width > 0 {
                let text = std::str::from_utf8(&bytes).unwrap();
                let ch = text.chars().next().unwrap();
                assert_eq!(ch.len_utf8(), 3);
                assert_eq!(ordinary, Some((ch, width)));
            }
        }
    }
}

//! What Unicode says about a code point that the screen needs: how many
//! columns it takes, and how it joins the code points around it into
//! grapheme clusters, as Unicode Standard Annex #29 says for extended
//! grapheme clusters. The data is generated from one version of Unicode.

use crate::unicode_data::RUNS;
use std::cell::Cell;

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

/// The properties of `c`, found in the run of code points that holds it.
fn props(c: char) -> Props {
    let c = u32::from(c);
    LAST_RUN.with(|last| {
        let (first, end, props) = last.get();
        if (first..end).contains(&c) {
            return props;
        }
        let run = RUNS.partition_point(|&run| run <= (c << 11 | 0x7ff)) - 1;
        let end = RUNS.get(run + 1).map_or(0x11_0000, |next| next >> 11);
        let found = (RUNS[run] >> 11, end, Props(RUNS[run] & 0x7ff));
        last.set(found);
        found.2
    })
}

thread_local! {
    /// The run of code points the last one looked up is in, as first, end
    /// and properties: text keeps to a few runs at a time, box drawing or
    /// a script's letters, and its code points are found again here.
    static LAST_RUN: Cell<(u32, u32, Props)> = const { Cell::new((0, 0, Props(0))) };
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

/// Columns a cluster takes: those of its widest code point, or 2 for a
/// pair of regional indicators, a flag, and for a code point that U+FE0F
/// turns into an emoji.
pub fn cluster_width(text: &str) -> usize {
    let (mut width, mut regional, mut before) = (0, 0, None);
    for c in text.chars() {
        let p = props(c);
        width = width.max(p.width());
        regional += usize::from(p.kind() == Kind::Regional);
        if c == '\u{fe0f}' && before.is_some_and(Props::has_emoji_variation) {
            width = 2;
        }
        before = Some(p);
    }
    if regional >= 2 { 2 } else { width }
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
        cluster.starts(c);
    }
    !cluster.starts(c)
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
    /// Takes `c` in: whether a cluster starts with it.
    fn starts(&mut self, c: char) -> bool {
        use Kind::*;
        let p = props(c);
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
        cluster.starts(first);
        let end = chars.find(|&(_, c)| cluster.starts(c)).map_or(rest.len(), |(at, _)| at);
        let (taken, left) = rest.split_at(end);
        rest = left;
        Some(taken)
    })
}

//! What a screen is made of: cells, each a character drawn in a style.

/// One position of the grid: a grapheme cluster drawn in a style. A wide
/// cluster takes two cells, the second of which holds no text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    /// The cluster as UTF-8 padded with zeros, when it fits in four bytes;
    /// else the index of its text among its screen's clusters.
    text: [u8; 4],
    pub style: Style,
    /// The columns the cluster takes, in the low two bits: 1, 2 for the
    /// first half of a wide cluster, 0 for its second half. `INDEXED` is
    /// set when `text` is an index; `WRAPPED` on the last cell of a row.
    shape: u8,
}

const INDEXED: u8 = 4;
/// The row this cell ends goes on in the next: autowrap took the text
/// there.
const WRAPPED: u8 = 8;

impl Cell {
    /// An empty cell: what a fresh screen holds and what erasing leaves.
    pub const BLANK: Self = Self { text: [b' ', 0, 0, 0], style: Style::DEFAULT, shape: 1 };

    /// A cell one column wide showing `c`.
    pub fn new(c: char, style: Style) -> Self {
        Self::with_width(c, style, 1)
    }

    /// A cell holding one printable ASCII character.
    pub(crate) const fn ascii(byte: u8, style: Style) -> Self {
        Self { text: [byte, 0, 0, 0], style, shape: 1 }
    }

    /// A complete three-byte character checked by `unicode::triple_width`.
    pub(crate) const fn triple([a, b, c]: [u8; 3], style: Style, width: usize) -> Self {
        Self { text: [a, b, c, 0], style, shape: width as u8 }
    }

    /// The byte of a cell [`Cell::as_ascii`] found printable ASCII.
    pub(crate) fn ascii_byte(&self) -> u8 {
        self.text[0]
    }

    /// The printable ASCII character the cell holds, if it holds one.
    pub(crate) fn as_ascii(&self) -> Option<u8> {
        let [byte, rest @ ..] = self.text;
        (self.shape == 1 && rest == [0; 3] && (0x20..0x7f).contains(&byte)).then_some(byte)
    }

    /// The printable ASCII character the cell holds, if it holds one in
    /// `pen`: every part compared at once, without a branch, as a row
    /// entering the history asks of each of its cells.
    #[inline(always)]
    pub(crate) fn ascii_in(&self, pen: &Style) -> Option<u8> {
        let [byte, rest @ ..] = self.text;
        let printable = byte.wrapping_sub(b' ') < 0x7f - b' ';
        let other = u32::from(rest[0] | rest[1] | rest[2] | (self.shape ^ 1)) | self.style.differs(pen);
        (other == 0 && printable).then_some(byte)
    }

    pub(crate) fn with_width(c: char, style: Style, width: usize) -> Self {
        let mut text = [0; 4];
        c.encode_utf8(&mut text);
        Self { text, style, shape: width as u8 }
    }

    /// A cell holding `text` itself, if it fits.
    pub(crate) fn inline(text: &str, style: Style, width: usize) -> Option<Self> {
        let bytes = text.as_bytes();
        let mut inline = [0; 4];
        inline.get_mut(..bytes.len())?.copy_from_slice(bytes);
        Some(Self { text: inline, style, shape: width as u8 })
    }

    /// A cell showing the cluster at `index` among its screen's clusters.
    pub(crate) fn indexed(index: u32, style: Style, width: usize) -> Self {
        Self { text: index.to_le_bytes(), style, shape: width as u8 | INDEXED }
    }

    /// The second half of a wide cluster drawn in `style`.
    pub(crate) fn tail(style: Style) -> Self {
        Self { text: [0; 4], style, shape: 0 }
    }

    /// Whether the row this cell ends goes on in the next, as autowrap took
    /// its text there.
    pub fn wrapped(&self) -> bool {
        self.shape & WRAPPED != 0
    }

    /// The cell ending a row that goes on in the next.
    pub(crate) fn ending_wrapped(self) -> Self {
        Self { shape: self.shape | WRAPPED, ..self }
    }

    /// The cell as it is within a line, not ending a row.
    pub(crate) fn unwrapped(self) -> Self {
        Self { shape: self.shape & !WRAPPED, ..self }
    }

    /// Whether this cell, ending a row that `next` goes on, is the blank a
    /// wide cluster left there as it went whole to the next row, rather
    /// than text: a blank that ends a row before a wide cluster is taken
    /// for one, a space printed there before one indistinguishable from it.
    pub(crate) fn spacer_before(&self, next: Option<&Cell>) -> bool {
        self.wrapped() && self.unwrapped() == Self::BLANK && next.is_some_and(|next| next.width() == 2)
    }

    /// How many columns the cell's cluster takes: 1, 2 for the first half
    /// of a wide cluster, 0 for its second half.
    pub fn width(&self) -> usize {
        usize::from(self.shape & 3)
    }

    /// Where the cell's text is among its screen's clusters, if it is there.
    pub(crate) fn index(&self) -> Option<u32> {
        (self.shape & INDEXED != 0).then(|| u32::from_le_bytes(self.text))
    }

    pub(crate) fn set_index(&mut self, index: u32) {
        self.text = index.to_le_bytes();
    }

    /// The text the cell holds itself: empty for the second half of a wide
    /// cluster, and for a cluster its screen holds.
    pub(crate) fn inline_text(&self) -> &str {
        if self.index().is_some() {
            return "";
        }
        let len = self.text.iter().position(|&b| b == 0).unwrap_or(4);
        std::str::from_utf8(&self.text[..len]).unwrap_or_default()
    }
}

/// How text is drawn: the pen a program sets with SGR, and the hyperlink
/// it sets with OSC 8.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Style {
    pub fg: Color,
    pub bg: Color,
    pub underline_color: Color,
    pub underline: Underline,
    pub attrs: Attrs,
    pub link: Link,
}

impl Style {
    pub const DEFAULT: Self = Self {
        fg: Color::DEFAULT,
        bg: Color::DEFAULT,
        underline_color: Color::DEFAULT,
        underline: Underline::None,
        attrs: Attrs::NONE,
        link: Link::NONE,
    };

    /// Nonzero where the styles differ: every part compared at once.
    #[inline(always)]
    fn differs(&self, other: &Self) -> u32 {
        let colors = self.fg.differs(other.fg) | self.bg.differs(other.bg) | self.underline_color.differs(other.underline_color);
        colors | u32::from(self.underline as u8 ^ other.underline as u8) | u32::from(self.attrs.0 ^ other.attrs.0) | u32::from(self.link.0 ^ other.link.0)
    }

    /// The style but for its link: what SGR sets.
    pub fn unlinked(self) -> Self {
        Self { link: Link::NONE, ..self }
    }
}

/// A hyperlink, by its number among its screen's links (see
/// `Screen::link`); a screen's numbers mean nothing to another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Link(u16);

impl Link {
    pub const NONE: Self = Self(0);

    pub(crate) fn of(index: usize) -> Self {
        Self(index as u16 + 1)
    }

    pub(crate) fn index(self) -> Option<usize> {
        self.0.checked_sub(1).map(usize::from)
    }
}

/// A color as the program named it; the theme decides what the default
/// colors and the first sixteen indexed ones look like. Four bytes that
/// all have a meaning: which kind of color, then its index or its red,
/// green and blue, zeros where it has none; so that two styles compare in
/// a few loads, as a row entering the history compares each of its cells'
/// with the pen.
#[derive(Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Color([u8; 4]);

/// What a [`Color`] is, to match on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorKind {
    Default,
    /// One of the 256 indexed colors.
    Indexed(u8),
    Rgb(u8, u8, u8),
}

impl Color {
    pub const DEFAULT: Self = Self([0; 4]);

    /// One of the 256 indexed colors.
    pub const fn indexed(n: u8) -> Self {
        Self([1, n, 0, 0])
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self([2, r, g, b])
    }

    /// Nonzero where the colors differ.
    #[inline(always)]
    fn differs(self, other: Self) -> u32 {
        u32::from_ne_bytes(self.0) ^ u32::from_ne_bytes(other.0)
    }

    pub const fn kind(self) -> ColorKind {
        match self.0 {
            [1, n, ..] => ColorKind::Indexed(n),
            [2, r, g, b] => ColorKind::Rgb(r, g, b),
            _ => ColorKind::Default,
        }
    }
}

impl std::fmt::Debug for Color {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.kind().fmt(f)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Underline {
    #[default]
    None,
    Single,
    Double,
    Curly,
    Dotted,
    Dashed,
}

/// The on-or-off parts of a style, one bit each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Attrs(u8);

impl Attrs {
    pub const NONE: Self = Self(0);
    pub const BOLD: Self = Self(1);
    pub const DIM: Self = Self(1 << 1);
    pub const ITALIC: Self = Self(1 << 2);
    pub const BLINK: Self = Self(1 << 3);
    pub const INVERSE: Self = Self(1 << 4);
    pub const HIDDEN: Self = Self(1 << 5);
    pub const STRIKE: Self = Self(1 << 6);
    pub const OVERLINE: Self = Self(1 << 7);

    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub(crate) fn set(&mut self, other: Self, on: bool) {
        match on {
            true => self.0 |= other.0,
            false => self.0 &= !other.0,
        }
    }
}

impl std::ops::BitOr for Attrs {
    type Output = Self;
    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

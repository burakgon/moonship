//! What a screen is made of: cells, each a character drawn in a style.

/// One position of the grid: a character drawn in a style. A wide
/// character takes two cells, the second of which holds no text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    /// The character as UTF-8, padded with zeros.
    text: [u8; 4],
    pub style: Style,
    /// How many columns the cell's text takes: 1, 2 for the first half of
    /// a wide character, 0 for its second half.
    width: u8,
}

impl Cell {
    /// An empty cell: what a fresh screen holds and what erasing leaves.
    pub const BLANK: Self = Self { text: [b' ', 0, 0, 0], style: Style::DEFAULT, width: 1 };

    /// A cell one column wide showing `c`.
    pub fn new(c: char, style: Style) -> Self {
        Self::with_width(c, style, 1)
    }

    pub(crate) fn with_width(c: char, style: Style, width: u8) -> Self {
        let mut text = [0; 4];
        c.encode_utf8(&mut text);
        Self { text, style, width }
    }

    /// The second half of a wide character drawn in `style`.
    pub(crate) fn tail(style: Style) -> Self {
        Self { text: [0; 4], style, width: 0 }
    }

    /// How many columns the cell's text takes: 1, 2 for the first half of
    /// a wide character, 0 for its second half.
    pub fn width(&self) -> usize {
        usize::from(self.width)
    }

    /// The cell's text; empty for the second half of a wide character.
    pub(crate) fn as_str(&self) -> &str {
        let len = match self.text[0] {
            0 => 0,
            0x00..=0x7f => 1,
            0xc0..=0xdf => 2,
            0xe0..=0xef => 3,
            _ => 4,
        };
        std::str::from_utf8(&self.text[..len]).unwrap_or_default()
    }
}

/// How text is drawn: the pen a program sets with SGR.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Style {
    pub fg: Color,
    pub bg: Color,
    pub underline_color: Color,
    pub underline: Underline,
    pub attrs: Attrs,
}

impl Style {
    pub const DEFAULT: Self = Self {
        fg: Color::Default,
        bg: Color::Default,
        underline_color: Color::Default,
        underline: Underline::None,
        attrs: Attrs::NONE,
    };
}

/// A color as the program named it; the theme decides what the default
/// colors and the first sixteen indexed ones look like.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Color {
    #[default]
    Default,
    /// One of the 256 indexed colors.
    Indexed(u8),
    Rgb(u8, u8, u8),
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

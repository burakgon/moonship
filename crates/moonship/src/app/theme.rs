//! The App's themes: light, dark and OLED (pure black), in the Quiet
//! design's colors, which are Apple's system colors.

use vt::Color;

/// An opaque color: red, green, blue.
pub type Rgb = [u8; 3];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub name: &'static str,
    pub background: Rgb,
    pub foreground: Rgb,
    pub cursor: Rgb,
    /// Behind selected text.
    pub selection: Rgb,
    /// The first sixteen indexed colors: black, red, green, yellow, blue,
    /// magenta, cyan, white, then their bright forms.
    pub palette: [Rgb; 16],
}

pub const LIGHT: Theme = Theme {
    name: "light",
    background: [0xff, 0xff, 0xff],
    foreground: [0x1d, 0x1d, 0x1f],
    cursor: [0x00, 0x7a, 0xff],
    selection: [0xb4, 0xd7, 0xff],
    palette: [
        [0x1d, 0x1d, 0x1f],
        [0xd7, 0x00, 0x15],
        [0x24, 0x8a, 0x3d],
        [0xb2, 0x50, 0x00],
        [0x00, 0x40, 0xdd],
        [0x89, 0x44, 0xab],
        [0x00, 0x71, 0xa4],
        [0xc7, 0xc7, 0xcc],
        [0x6e, 0x6e, 0x73],
        [0xff, 0x3b, 0x30],
        [0x34, 0xc7, 0x59],
        [0xff, 0x95, 0x00],
        [0x00, 0x7a, 0xff],
        [0xaf, 0x52, 0xde],
        [0x32, 0xad, 0xe6],
        [0xf2, 0xf2, 0xf7],
    ],
};

pub const DARK: Theme = Theme {
    name: "dark",
    background: [0x1c, 0x1c, 0x1e],
    foreground: [0xf2, 0xf2, 0xf7],
    cursor: [0x0a, 0x84, 0xff],
    selection: [0x3f, 0x63, 0x8b],
    palette: DARK_PALETTE,
};

/// Dark, on true black, which an OLED display leaves unlit.
pub const OLED: Theme = Theme { name: "oled", background: [0, 0, 0], foreground: [0xe5, 0xe5, 0xea], ..DARK };

const DARK_PALETTE: [Rgb; 16] = [
    [0x2c, 0x2c, 0x2e],
    [0xff, 0x45, 0x3a],
    [0x30, 0xd1, 0x58],
    [0xff, 0xd6, 0x0a],
    [0x0a, 0x84, 0xff],
    [0xbf, 0x5a, 0xf2],
    [0x64, 0xd2, 0xff],
    [0xd1, 0xd1, 0xd6],
    [0x63, 0x63, 0x66],
    [0xff, 0x6b, 0x61],
    [0x5d, 0xe0, 0x7d],
    [0xff, 0xe0, 0x5c],
    [0x40, 0x9c, 0xff],
    [0xda, 0x8f, 0xff],
    [0x8a, 0xe0, 0xff],
    [0xff, 0xff, 0xff],
];

pub const THEMES: [Theme; 3] = [LIGHT, DARK, OLED];

impl Theme {
    pub fn named(name: &str) -> Option<Theme> {
        THEMES.into_iter().find(|t| t.name == name)
    }

    /// What a color looks like in this theme; `default` stands for
    /// `Color::Default`.
    pub fn color(&self, color: Color, default: Rgb) -> Rgb {
        match color {
            Color::Default => default,
            Color::Rgb(r, g, b) => [r, g, b],
            Color::Indexed(i @ 0..16) => self.palette[usize::from(i)],
            // The 6x6x6 cube, as xterm defines it.
            Color::Indexed(i @ 16..232) => {
                let level = |n: u8| if n == 0 { 0 } else { 55 + 40 * n };
                let i = i - 16;
                [level(i / 36), level(i / 6 % 6), level(i % 6)]
            }
            // The 24 grays.
            Color::Indexed(i) => {
                let gray = 8 + 10 * (i - 232);
                [gray, gray, gray]
            }
        }
    }
}

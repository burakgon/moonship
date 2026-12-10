//! The App's themes: light, dark and OLED (pure black): Apple's system
//! colors for text and Statuses, around Terminals shown on cards.

use vt::{Color, ColorKind};

/// An opaque color: red, green, blue.
pub type Rgb = [u8; 3];

/// A color and how opaque it is: red, green, blue, alpha.
pub type Rgba = [u8; 4];

/// The App's own colors, around its Terminals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chrome {
    /// The window under everything: the Sidebar lies on it, and the cards
    /// the Main area shows its Terminals in.
    pub window: Rgb,
    /// A row's title, and an Agent's message.
    pub label: Rgb,
    pub secondary: Rgb,
    /// The row of the Terminal keys go to, and the shadow under it.
    pub focus: Rgba,
    pub focus_shadow: Rgba,
    /// The square behind a row's icon, and the box a Split's rows share.
    pub tile: Rgba,
    pub group: Rgba,
    /// Lines that part things, and the edge of a Terminal's card.
    pub rule: Rgba,
    pub edge: Rgba,
    /// How much the Panes keys do not go to are dimmed.
    pub dim: u8,
    /// The Statuses' colors: idle, working, blocked, done, error.
    pub status: [Rgb; 5],
    /// A row taken up by the pointer, and the shadow it casts.
    pub lifted: Rgb,
    pub shadow: Rgba,
    /// A card on the Sidebar, as the Attention strip's, and the cards shown
    /// over the window: opaque.
    pub card: Rgb,
    /// The chosen segment of a segmented control, as AppKit draws it.
    pub chosen: Rgb,
}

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
    pub chrome: Chrome,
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
    chrome: Chrome {
        window: [0xf2, 0xf2, 0xf5],
        label: [0x1d, 0x1d, 0x1f],
        secondary: [0x6e, 0x6e, 0x73],
        focus: [0xff, 0xff, 0xff, 0xff],
        focus_shadow: [0, 0, 0, 0x24],
        tile: [0, 0, 0, 0x0e],
        group: [0, 0, 0, 0x07],
        rule: [0, 0, 0, 0x14],
        edge: [0, 0, 0, 0x1a],
        dim: 0x52,
        status: [[0x8e, 0x8e, 0x93], [0x00, 0x7a, 0xff], [0xff, 0x95, 0x00], [0x34, 0xc7, 0x59], [0xff, 0x3b, 0x30]],
        lifted: [0xff, 0xff, 0xff],
        shadow: [0, 0, 0, 0x2e],
        card: [0xff, 0xff, 0xff],
        chosen: [0xff, 0xff, 0xff],
    },
};

pub const DARK: Theme = Theme {
    name: "dark",
    background: [0x1c, 0x1c, 0x1e],
    foreground: [0xf2, 0xf2, 0xf7],
    cursor: [0x0a, 0x84, 0xff],
    selection: [0x3f, 0x63, 0x8b],
    palette: DARK_PALETTE,
    chrome: Chrome {
        window: [0x2c, 0x2c, 0x2f],
        label: [0xf5, 0xf5, 0xf7],
        secondary: [0x98, 0x98, 0x9d],
        focus: [0xff, 0xff, 0xff, 0x17],
        focus_shadow: [0, 0, 0, 0],
        tile: [0xff, 0xff, 0xff, 0x14],
        group: [0xff, 0xff, 0xff, 0x0a],
        rule: [0xff, 0xff, 0xff, 0x14],
        edge: [0xff, 0xff, 0xff, 0x12],
        dim: 0x52,
        status: [[0x8e, 0x8e, 0x93], [0x0a, 0x84, 0xff], [0xff, 0x9f, 0x0a], [0x30, 0xd1, 0x58], [0xff, 0x45, 0x3a]],
        lifted: [0x3d, 0x3d, 0x41],
        shadow: [0, 0, 0, 0x80],
        card: [0x38, 0x38, 0x3b],
        chosen: [0x5c, 0x5c, 0x60],
    },
};

/// Dark, on true black, which an OLED display leaves unlit: the Sidebar too.
pub const OLED: Theme = Theme {
    name: "oled",
    background: [0, 0, 0],
    foreground: [0xe5, 0xe5, 0xea],
    chrome: Chrome {
        window: [0, 0, 0],
        label: [0xe5, 0xe5, 0xea],
        secondary: [0x8e, 0x8e, 0x93],
        focus: [0xff, 0xff, 0xff, 0x1c],
        tile: [0xff, 0xff, 0xff, 0x1c],
        group: [0xff, 0xff, 0xff, 0x0d],
        edge: [0xff, 0xff, 0xff, 0x26],
        lifted: [0x24, 0x24, 0x26],
        card: [0x16, 0x16, 0x17],
        chosen: [0x3a, 0x3a, 0x3c],
        ..DARK.chrome
    },
    ..DARK
};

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

    /// Whether the theme is a dark one: its background darker than gray.
    pub fn is_dark(&self) -> bool {
        self.background.iter().map(|&c| u32::from(c)).sum::<u32>() < 3 * 128
    }

    /// The colors of text the find bar found, ink and background: the
    /// Blocked orange, as macOS marks what it finds in yellow, under the
    /// light theme's ink, in every theme.
    pub fn found(&self) -> (Rgb, Rgb) {
        (LIGHT.foreground, self.chrome.status[2])
    }

    /// What a color looks like in this theme; `default` stands for
    /// `Color::DEFAULT`.
    pub fn color(&self, color: Color, default: Rgb) -> Rgb {
        match color.kind() {
            ColorKind::Default => default,
            ColorKind::Rgb(r, g, b) => [r, g, b],
            ColorKind::Indexed(i @ 0..16) => self.palette[usize::from(i)],
            // The 6x6x6 cube, as xterm defines it.
            ColorKind::Indexed(i @ 16..232) => {
                let level = |n: u8| if n == 0 { 0 } else { 55 + 40 * n };
                let i = i - 16;
                [level(i / 36), level(i / 6 % 6), level(i % 6)]
            }
            // The 24 grays.
            ColorKind::Indexed(i) => {
                let gray = 8 + 10 * (i - 232);
                [gray, gray, gray]
            }
        }
    }
}

//! The App: Moonship's window onto its Terminals, drawn with Metal.

mod alerts;
mod as_jpeg;
mod attached;
mod boxes;
pub(crate) mod browser_agents;
mod browser_pane;
pub(crate) mod browser_profiles;
mod browser_page;
mod browser_elements;
pub mod glyphs;
mod kept;
mod lens;
mod models_used;
mod line_notes;
mod keys;
mod look;
mod look_sheet;
pub(crate) mod page;
mod pane;
mod popup;
mod picker;
mod recents;
pub mod renderer;
mod card;
mod compare;
mod changes;
mod finder;
mod folders;
pub(crate) mod foot;
pub(crate) mod new_tab;
mod agent_picker;
mod marks;
mod agents;
pub(crate) mod new_work;
mod new_workspace;
mod starts;
pub(crate) mod projects;
mod pull_marks;
mod pull_page;
mod projects_page;
mod pull_request;
mod word_lines;
mod aloud;
mod writer;
mod zipped;
pub(crate) mod files;
mod first_message;
mod question;
mod computers;
mod connection;
mod conversations;
mod curve;
mod find_bar;
mod door;
mod devices;
#[cfg(all(test, target_os = "linux"))]
mod dice;
mod forwards;
mod helpers;
pub mod icons;
mod mcp_page;
mod menus;
mod multiline;
mod releases;
mod naming;
mod search;
mod setting_up;
mod settings_screen;
mod place_keys;
pub mod plain;
pub mod shortcuts;
mod shortcuts_page;
mod looked;
mod said;
pub(crate) mod shipping;
mod shown;
mod sidebar;
pub mod sounds;
mod sprites;
pub(crate) mod talk;
mod tasks_page;
mod awake_card;
mod task_rows;
mod pulls_page;
mod sending;
mod snap;
mod servers;
mod trail;
pub mod updater;
mod updates_page;
pub mod theme;
mod text_field;
mod text_keys;
mod undo;
mod tidy;
mod rings;
mod webs;
pub(crate) mod welcome;
pub(crate) mod voice;
pub mod window;
mod windows;
mod actions;
mod editors;

use std::path::Path;

pub(crate) use talk::{LOOKS, Looks};
use glyphs::Glyphs;
use desktop::font::Font;
use desktop::graphics::Target;
use renderer::{Renderer, View};
use theme::Theme;
/// How an answer is written and shown, for what is said of it too
/// (`chat::aloud`).
pub(crate) use talk::{markdown, visual::blocks as blocks_of_answer};

/// The font size, in points, and pixels to a point, as on a Retina display.
pub const FONT_SIZE: f64 = 13.0;
pub const SCALE: f64 = 2.0;

/// Draws a screen into a PNG, a pixel for each of its cells' pixels, in a
/// font.
pub fn render_png(screen: &vt::Screen, theme: &Theme, font: Font, path: &Path) -> Result<(), String> {
    let mut glyphs = Glyphs::new(font, SCALE);
    let mut renderer = Renderer::new()?;
    let (cols, rows) = screen.size();
    let size = (
        usize::from(cols) * glyphs.cell.0,
        usize::from(rows) * glyphs.cell.1,
    );
    let texture =
        renderer
            .device()
            .texture(desktop::graphics::PixelFormat::Bgra8, size.0, size.1, true)?;
    let grid = renderer::Grid::fit((0, 0), size, glyphs.cell, screen.size());
    let view = View {
        id: 0,
        connection: 0,
        screen,
        pictures: (screen, 0),
        grid,
        covered: false,
        cursor: true,
        focused: true,
        copy_cursor: None,
        composing: ("", 0),
        selection: None,
        link: None,
        found: None,
        lit: &[],
    };
    let frame = renderer.draw(
        Target::Texture(&texture),
        size,
        theme.background,
        theme,
        &mut glyphs,
        &[],
        &[view],
        &[],
    )?;
    frame.commit();
    frame.wait();
    desktop::png::write(path, size.0, size.1, &texture.read())
}

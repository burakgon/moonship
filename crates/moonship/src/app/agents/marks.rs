//! The agent's tile, the ring and the meter, as the Agents page, its
//! popover and the bar draw them. The picker's branch owns these in
//! `app/marks.rs` with the tints in `app/theme.rs`: this is a copy with the
//! same names and signatures and a table of tints of its own, so that
//! where the branches meet this file goes and `marks` is that module.
//!
//! The renderer draws no arc: the ring is drawn here, once for each size,
//! share and pair of colours, as a picture of its own pixels, its edges
//! smoothed by sixteen samples a pixel, and kept for the frames after.
use super::super::{
    card::{Paint, tint},
    icons::Icon,
    new_tab::Tone,
    renderer::{self, Mark},
    sidebar::Rect,
    theme::{Rgb, Rgba, Theme},
};
use crate::agents::Agent;

/// The maker's tint for a tile, and the ink of its glyph: the mock-up's
/// `.m-claude`, `.m-codex`, `.m-agy`, `.m-pi`, `.m-oc` and `.m-term`, the
/// dark values for OLED too. Over the card a tile of the dark themes is
/// the maker's colour at about a fifth.
fn tints(agent: Option<Agent>, theme: &Theme) -> (Rgba, Rgb) {
    let c = &theme.chrome;
    let dark = theme.is_dark();
    // The mock-up's `--tilebg`: a tenth of white, a little less where the
    // ground is not black; a breath of blue on light.
    let plain = match (dark, theme.background == [0, 0, 0]) {
        (true, true) => [0xff, 0xff, 0xff, 0x1c],
        (true, false) => [0xff, 0xff, 0xff, 0x17],
        (false, _) => [20, 40, 90, 0x12],
    };
    match (agent, dark) {
        (Some(Agent::Claude), true) => ([217, 119, 87, 0x38], [0xee, 0x9a, 0x7b]),
        (Some(Agent::Claude), false) => ([0xfb, 0xe3, 0xd9, 0xff], [0xb9, 0x53, 0x2f]),
        (Some(Agent::Antigravity), true) => ([110, 140, 255, 0x38], [0x93, 0xab, 0xff]),
        (Some(Agent::Antigravity), false) => ([0xdf, 0xe6, 0xff, 0xff], [0x3d, 0x5b, 0xd6]),
        (Some(Agent::Pi), true) => ([170, 130, 255, 0x33], [0xc0, 0xa8, 0xff]),
        (Some(Agent::Pi), false) => ([0xec, 0xe4, 0xff, 0xff], [0x6a, 0x45, 0xc4]),
        (Some(Agent::OpenCode), _) => (plain, c.secondary),
        (Some(Agent::Codex) | None, _) => (plain, c.label),
    }
}

/// What dims the window under the Agents page: the mock-up's scrim.
pub fn scrim(theme: &Theme) -> Rgba {
    match (theme.is_dark(), theme.background == [0, 0, 0]) {
        (true, true) => [0, 0, 0, 0x9e],
        (true, false) => [10, 11, 14, 0x8c],
        (false, _) => [40, 46, 60, 0x47],
    }
}

/// An agent's tile: the maker's tint with its glyph. Drawn as large as `at`
/// (16, 20 or 34 points square; radius 5, 6, 10). `None` is the shell.
pub fn tile(p: &mut Paint<'_, '_>, at: Rect, agent: Option<Agent>, theme: &Theme) {
    let side = f64::from(at.width.min(at.height)) / p.scale;
    let (radius, glyph) = match side {
        ..=17. => (5., 11.),
        ..=26. => (6., 14.),
        _ => (10., 22.),
    };
    let (face, ink) = tints(agent, theme);
    p.fill(at, radius, face);
    let icon = agent.map_or(Icon::Prompt, |agent| Icon::agent(agent.name()));
    p.sized(at, icon, glyph, ink);
}

/// The ink of a tone where it fills: the share left, plain; the warning's
/// amber and the error's red as the Statuses have them.
pub fn fill(tone: Tone, theme: &Theme) -> Rgb {
    let c = &theme.chrome;
    match tone {
        Tone::Plain => c.secondary,
        Tone::Dim => c.tertiary,
        Tone::Warning => c.status[2],
        Tone::Error => c.status[4],
    }
}

/// What is left, as a ring: `left` from 0 to 1, clockwise from 12 o'clock,
/// round caps.
pub fn ring(p: &mut Paint<'_, '_>, at: Rect, left: f32, tone: Tone, theme: &Theme) {
    let side = at.width.min(at.height).max(1);
    let x = at.x + (at.width - side) / 2;
    let y = at.y + (at.height - side) / 2;
    let track = theme.chrome.rule;
    let ink = tint(fill(tone, theme), 0xff);
    // At most one step a pixel of the ring's length: what tells shares
    // apart that the eye could not.
    let steps = 120;
    let share = (left.clamp(0., 1.) * steps as f32).round() as u32;
    let key = picture_key(side as u32, share, steps, track, ink);
    if !renderer::has_picture(key) {
        renderer::give_picture(key, side as usize, side as usize, ring_pixels(side as usize, f64::from(share) / f64::from(steps), track, ink));
    }
    p.marks.push(Mark::Picture { key, x, y, width: side as u16, height: side as u16 });
}

/// The track alone, where what is left is being asked.
pub fn track(p: &mut Paint<'_, '_>, at: Rect, theme: &Theme) {
    ring(p, at, 0., Tone::Plain, theme);
}

/// A picture's key, apart from those of a chat's pictures, which are
/// hashes: by its own tag in the top bits.
fn picture_key(side: u32, share: u32, steps: u32, track: Rgba, ink: Rgba) -> u64 {
    let mut key = 0xcbf2_9ce4_8422_2325_u64;
    for byte in side.to_le_bytes().into_iter().chain(share.to_le_bytes()).chain(steps.to_le_bytes()).chain(track).chain(ink) {
        key = (key ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    (0x52_49_4e_47 << 32) | (key & 0xffff_ffff)
}

/// A ring `side` pixels square, as the mock-up draws it in 14 points: of
/// radius 6 and stroke 2.4 in a box of 16, the track whole in `track` and
/// `share` of it in `ink` from the top clockwise, its ends round. Red,
/// green, blue and alpha, multiplied by alpha, rows from the top.
pub fn ring_pixels(side: usize, share: f64, track: Rgba, ink: Rgba) -> Vec<u8> {
    use std::f64::consts::TAU;
    let unit = side as f64 / 16.;
    let (centre, radius, half) = (side as f64 / 2., 6. * unit, 1.2 * unit);
    let span = share.clamp(0., 1.) * TAU;
    let end = (centre + radius * span.sin(), centre - radius * span.cos());
    let start = (centre, centre - radius);
    let near = |x: f64, y: f64| -> (bool, bool) {
        let (dx, dy) = (x - centre, y - centre);
        let off = ((dx * dx + dy * dy).sqrt() - radius).abs();
        let on_track = off <= half;
        if span <= 0. {
            return (on_track, false);
        }
        // Clockwise from 12 o'clock, as a share of the turn.
        let angle = dx.atan2(-dy).rem_euclid(TAU);
        let along = angle <= span && off <= half;
        let cap = |(cx, cy): (f64, f64)| ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() <= half;
        (on_track, along || cap(start) || cap(end))
    };
    let mut pixels = vec![0u8; side * side * 4];
    const N: usize = 4;
    for row in 0..side {
        for column in 0..side {
            let (mut on_track, mut on_ink) = (0usize, 0usize);
            for sy in 0..N {
                for sx in 0..N {
                    let x = column as f64 + (sx as f64 + 0.5) / N as f64;
                    let y = row as f64 + (sy as f64 + 0.5) / N as f64;
                    let (t, i) = near(x, y);
                    on_ink += usize::from(i);
                    on_track += usize::from(t && !i);
                }
            }
            let samples = (N * N) as f64;
            // Each sample takes the ink where it is on the arc, the track
            // where it is only on that: their premultiplied sum.
            let mut out = [0f64; 4];
            for (color, count) in [(ink, on_ink), (track, on_track)] {
                let share = count as f64 / samples * f64::from(color[3]) / 255.;
                for (at, channel) in out.iter_mut().take(3).enumerate() {
                    *channel += f64::from(color[at]) * share;
                }
                out[3] += 255. * share;
            }
            let at = (row * side + column) * 4;
            for (n, value) in out.iter().enumerate() {
                pixels[at + n] = value.round().clamp(0., 255.) as u8;
            }
        }
    }
    pixels
}

/// What is left, as a bar 4 points high with round ends: the picker's,
/// kept with its signature for where the branches meet.
#[allow(dead_code)]
pub fn meter(p: &mut Paint<'_, '_>, at: Rect, left: f32, tone: Tone, theme: &Theme) {
    let high = p.px(4.).min(at.height).max(1);
    let bar = Rect { y: at.y + (at.height - high) / 2, height: high, ..at };
    p.fill(bar, 2., theme.chrome.rule);
    let wide = (f64::from(bar.width) * f64::from(left.clamp(0., 1.))).round() as i32;
    if wide > 0 {
        p.fill(Rect { width: wide.max(high), ..bar }, 2., tint(fill(tone, theme), 0xff));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pixel at a point of the ring's box of 16, at `side` pixels.
    fn at(pixels: &[u8], side: usize, (x, y): (f64, f64)) -> [u8; 4] {
        let (column, row) = ((x * side as f64 / 16.) as usize, (y * side as f64 / 16.) as usize);
        let n = (row * side + column) * 4;
        [pixels[n], pixels[n + 1], pixels[n + 2], pixels[n + 3]]
    }

    #[test]
    fn a_ring_is_as_long_as_what_is_left_clockwise_from_the_top_over_its_track() {
        let (track, ink) = ([255, 255, 255, 0x16], [0xff, 0x9f, 0x0a, 0xff]);
        for side in [14, 28, 42] {
            let quarter = ring_pixels(side, 0.25, track, ink);
            // On the arc at its top and at three o'clock, the ink whole.
            assert_eq!(at(&quarter, side, (8.3, 2.0)), [0xff, 0x9f, 0x0a, 0xff], "{side}");
            assert_eq!(at(&quarter, side, (14.0, 7.0)), [0xff, 0x9f, 0x0a, 0xff], "{side}");
            // At six and nine o'clock, the track alone, as translucent as
            // the rule.
            let bottom = at(&quarter, side, (8.3, 14.0));
            assert!(bottom[3] > 0 && bottom[3] <= 0x16 && bottom[0] == bottom[3], "{side}: {bottom:?}");
            // Nothing in the middle or at the corners.
            assert_eq!(at(&quarter, side, (8.0, 8.0))[3], 0);
            assert_eq!(at(&quarter, side, (0.5, 0.5))[3], 0);
            // Round ends: a little past three o'clock is ink still, as the
            // cap reaches; well past it the track.
            assert!(at(&quarter, side, (13.9, 8.9))[3] >= 0xe0, "{side}");
            assert!(at(&quarter, side, (13.0, 11.5))[3] <= 0x16, "{side}");
            // Whole, and none: all ink, and the track all round.
            let whole = ring_pixels(side, 1.0, track, ink);
            assert_eq!(at(&whole, side, (8.3, 14.0)), [0xff, 0x9f, 0x0a, 0xff]);
            let none = ring_pixels(side, 0.0, track, ink);
            assert!(at(&none, side, (8.3, 2.0))[3] <= 0x16 && at(&none, side, (8.3, 2.0))[3] > 0);
        }
    }

    #[test]
    fn a_ring_drawn_at_one_size_and_share_is_kept_and_drawn_again() {
        let theme = crate::app::theme::OLED;
        let mut marks = Vec::new();
        let mut p = Paint { marks: &mut marks, scale: 2. };
        let r = Rect { x: 10, y: 10, width: 28, height: 28 };
        ring(&mut p, r, 0.81, Tone::Plain, &theme);
        ring(&mut p, r, 0.81, Tone::Plain, &theme);
        ring(&mut p, r, 0.12, Tone::Warning, &theme);
        let keys: Vec<u64> = marks.iter().filter_map(|mark| if let Mark::Picture { key, .. } = mark { Some(*key) } else { None }).collect();
        assert_eq!(keys.len(), 3);
        assert!(keys[0] == keys[1] && keys[0] != keys[2]);
        assert!(keys.iter().all(|key| renderer::has_picture(*key) && key >> 32 == 0x52_49_4e_47));
    }
}

//! The marks drawn wherever an agent is chosen or managed: an agent's tile,
//! and what an account has left as a ring or as a small meter, each in the
//! tone that says how little is left.
use super::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::{Rgb, Theme},
};
use crate::agents::Agent;

/// How a word stands out from the row it is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Warning,
    Error,
}

/// The ink of a ring or a meter in a tone: the secondary colour, the
/// "blocked" colour where little is left and the "error"
/// colour where nothing is.
pub fn stroke(tone: Tone, theme: &Theme) -> Rgb {
    let c = &theme.chrome;
    match tone {
        Tone::Plain => c.secondary,
        Tone::Warning => c.status[2],
        Tone::Error => c.status[4],
    }
}

/// An agent's tile: the maker's tint with its glyph. Drawn as large as `at`
/// (16, 20 or 34 points square; radius 5, 6, 10). `None` is the shell. An
/// agent without a mark of its own shows the first letter of its name, as
/// a project's tile shows its letters; the star is for an agent not named.
pub fn tile(p: &mut Paint<'_, '_>, at: Rect, agent: Option<Agent>, theme: &Theme) {
    let glyph = match agent {
        Some(agent) => Icon::agent(agent.name()),
        None => Icon::Prompt,
    };
    let letter = agent.filter(|agent| glyph == Icon::Agent && agent.title() != "Agent").and_then(|agent| agent.title().chars().find(|c| c.is_alphanumeric())).map(|c| c.to_uppercase().to_string());
    match letter {
        Some(letter) => {
            let (face, ink) = theme.agent_tint(agent);
            let side = f64::from(at.width.min(at.height)) / p.scale;
            p.fill(at, radius_of(side), tint(face, 0xff));
            let style = if side >= 30. { Style::Task } else { Style::Chip };
            p.text(at, &letter, style, Align::Center, ink);
        }
        None => tile_of(p, at, glyph, theme.agent_tint(agent)),
    }
}

/// A tile's corners at a side, in points: the mock-up's three, and as much
/// of the side between them.
fn radius_of(side: f64) -> f64 {
    match side.round() as i32 {
        16 => 5.,
        20 => 6.,
        34 => 10.,
        _ => side * 0.3,
    }
}

/// A tile with another glyph, in a tint as `Theme::agent_tint` gives one:
/// the shell's, for what else opens in a tab.
pub fn tile_of(p: &mut Paint<'_, '_>, at: Rect, glyph: Icon, (face, ink): (Rgb, Rgb)) {
    let side = f64::from(at.width.min(at.height)) / p.scale;
    // The mock-up's three sizes, and as much of the side between them.
    let (radius, inner) = match side.round() as i32 {
        16 => (5., 11.),
        20 => (6., 14.),
        34 => (10., 22.),
        _ => (side * 0.3, side * 0.68),
    };
    p.fill(at, radius, tint(face, 0xff));
    // An agent's mark fills more of its box than the shell's prompt: both
    // are drawn as heavy as the mock-up's.
    let inner = if matches!(glyph, Icon::Claude | Icon::Codex | Icon::OpenCode | Icon::Pi | Icon::Antigravity) { inner * 0.86 } else { inner };
    p.sized(at, glyph, inner, ink);
}

/// What is left, as a ring: `left` from 0 to 1, clockwise from 12
/// o'clock, round caps.
pub fn ring(p: &mut Paint<'_, '_>, at: Rect, left: f32, tone: Tone, theme: &Theme) {
    let side = at.width.min(at.height);
    let (x, y) = (at.x + (at.width - side) / 2, at.y + (at.height - side) / 2);
    let side = side.max(1) as u16;
    // The track, the whole ring, in the colour of a rule; over it as much
    // as is left.
    p.marks.push(Mark::Icon { icon: Icon::Share(100), side, x, y, color: theme.chrome.rule });
    let hundredths = (left.clamp(0., 1.) * 100.).round() as u8;
    if hundredths > 0 {
        p.marks.push(Mark::Icon { icon: Icon::Share(hundredths), side, x, y, color: tint(stroke(tone, theme), 0xff) });
    }
}

/// What is left, as a bar 4 points high with round ends.
pub fn meter(p: &mut Paint<'_, '_>, at: Rect, left: f32, tone: Tone, theme: &Theme) {
    let high = p.px(4.).min(at.height).max(1);
    let bar = Rect { y: at.y + (at.height - high) / 2, height: high, ..at };
    let round = f64::from(high) / p.scale / 2.;
    p.fill(bar, round, theme.chrome.rule);
    let wide = (f64::from(bar.width) * f64::from(left.clamp(0., 1.))).round() as i32;
    if wide > 0 {
        // Never narrower than it is high: its ends stay round.
        p.fill(Rect { width: wide.max(high), ..bar }, round, tint(stroke(tone, theme), 0xff));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::theme::{DARK, LIGHT, OLED};

    fn drawn(draw: impl FnOnce(&mut Paint<'_, '_>)) -> Vec<Mark<'static>> {
        let mut marks = Vec::new();
        draw(&mut Paint { marks: &mut marks, scale: 2. });
        marks
    }

    #[test]
    fn a_ring_is_its_track_and_over_it_as_much_as_is_left_in_its_tone() {
        let at = Rect { x: 10, y: 20, width: 28, height: 28 };
        let marks = drawn(|p| ring(p, at, 0.81, Tone::Plain, &OLED));
        let icons: Vec<_> = marks.iter().filter_map(|mark| if let Mark::Icon { icon, side, x, y, color } = mark { Some((*icon, *side, *x, *y, *color)) } else { None }).collect();
        assert_eq!(icons, [(Icon::Share(100), 28, 10, 20, OLED.chrome.rule), (Icon::Share(81), 28, 10, 20, tint(OLED.chrome.secondary, 0xff))]);
        // Little left is in the "blocked" colour, nothing in the "error"
        // colour, and nothing left draws the track alone.
        let ink = |left: f32, tone: Tone| drawn(|p| ring(p, at, left, tone, &LIGHT)).into_iter().filter_map(|mark| if let Mark::Icon { color, .. } = mark { Some(color) } else { None }).collect::<Vec<_>>();
        assert_eq!(ink(0.12, Tone::Warning)[1], tint(LIGHT.chrome.status[2], 0xff));
        assert_eq!(ink(0., Tone::Error), [LIGHT.chrome.rule]);
    }

    #[test]
    fn a_meter_fills_its_track_as_far_as_is_left_and_stays_round_when_little_is() {
        let at = Rect { x: 0, y: 0, width: 80, height: 20 };
        let rects = |left: f32| {
            drawn(|p| meter(p, at, left, Tone::Plain, &DARK)).into_iter().filter_map(|mark| if let Mark::Rect { x, y, width, height, radius, .. } = mark { Some((x, y, width, height, radius)) } else { None }).collect::<Vec<_>>()
        };
        assert_eq!(rects(0.9), [(0, 6, 80, 8, 4), (0, 6, 72, 8, 4)]);
        assert_eq!(rects(0.01), [(0, 6, 80, 8, 4), (0, 6, 8, 8, 4)]);
        assert_eq!(rects(0.), [(0, 6, 80, 8, 4)]);
    }
}

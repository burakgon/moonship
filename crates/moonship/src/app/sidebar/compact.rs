//! In a narrow window keep the terminal usable without changing saved
//! sidebar preferences. The same picker includes collapsed computers.
use super::{Bar, Button, Icon, Mark, Rect, Theme, size};
use crate::app::card::Paint;
use crate::app::glyphs::Style;
use crate::app::renderer::Align;

pub(super) const WORKING_WIDTH: f64 = 280.0;

impl Bar {
    pub fn compact(&self) -> bool {
        self.size.0 > 0
            && (self.size.0 as f64)
                < (size::LEAST_WIDTH + WORKING_WIDTH + size::MARGIN) * self.scale
    }

    pub(super) fn shelved(&self) -> bool {
        self.hidden || self.compact()
    }

    pub(super) fn compact_actions(&self) -> impl Iterator<Item = (Button, Rect)> {
        let px = |points: f64| (points * self.scale).round() as i32;
        let left = if self.full_screen || cfg!(target_os = "linux") {
            size::MARGIN
        } else {
            size::LIGHTS + size::MARGIN
        };
        let limit = (self.size.0 as i32).saturating_sub(px(size::MARGIN));
        let mut end = limit;
        let mut space = if self.compact() && !self.hidden {
            limit - px(left)
        } else {
            0
        };
        // Keep at least a single switcher reachable. Prefer the full label
        // over lower-priority shortcuts on an unusually narrow display.
        let wide = space >= px(272.) || (space < px(132.) && space >= px(102.));
        let secondary = if self.tabs.actions.iter().any(|(b, _)| *b == Button::NewTerminal) {
            Button::Tool(super::Tool::Board)
        } else {
            Button::NewTerminal
        };
        let mut actions = [None; 6];
        for (index, (button, width)) in [
            (Button::Terminals, if wide { 102. } else { 30. }),
            (secondary, 30.),
            (Button::Tool(super::Tool::Agents), 30.),
            (Button::Computers, 30.),
            (Button::Commands, 30.),
            (Button::Tool(super::Tool::Files), 30.),
        ]
        .into_iter()
        .enumerate()
        {
            if space < px(width) {
                break;
            }
            let side = px(width);
            actions[index] = Some((
                button,
                Rect {
                    x: 0,
                    y: px(2.),
                    width: side,
                    height: px(28.),
                },
            ));
            space -= side + px(4.);
        }
        for (_, rect) in actions.iter_mut().rev().flatten() {
            rect.x = end - rect.width;
            end = rect.x - px(4.);
        }
        actions.into_iter().flatten()
    }

    pub(super) fn compact_switcher(
        &self,
        at: Rect,
        over: bool,
        theme: &Theme,
        marks: &mut Vec<Mark<'_>>,
    ) {
        let chrome = &theme.chrome;
        let mut p = Paint {
            marks,
            scale: self.scale,
        };
        if !over {
            p.fill(p.inset(at, 0., 1.), 7., chrome.group);
        }
        if at.width >= p.px(90.) {
            p.text(
                Rect {
                    x: at.x + p.px(8.),
                    width: at.width - p.px(30.),
                    ..at
                },
                "Terminals",
                Style::Message,
                Align::Start,
                chrome.label,
            );
            p.icon(
                Rect {
                    x: at.x + at.width - p.px(24.),
                    width: p.px(20.),
                    ..at
                },
                Icon::Down,
                chrome.secondary,
            );
        } else {
            p.icon(at, Icon::Prompt, chrome.label);
        }
        if !self.sidebar.unseen.is_empty() {
            let side = p.px(7.);
            let [r, g, b] = chrome.status[1];
            p.fill(
                Rect {
                    x: at.x + at.width - side,
                    y: at.y,
                    width: side,
                    height: side,
                },
                3.5,
                [r, g, b, 255],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{app::sidebar::Shared, layout::Node};

    #[test]
    fn shrinking_reserves_readable_space_and_restores_the_requested_width() {
        let mut bar = Bar::new(Shared::default());
        bar.sidebar.rows.push(Node::Terminal(1));
        bar.set_width(340.);
        for scale in [1., 1.25, 2.] {
            for width in [
                960., 600., 508., 507., 355., 320., 240., 150., 100., 340., 600., 920.,
            ] {
                let pixels = |n: f64| (n * scale).round() as usize;
                bar.lay_out((pixels(width), pixels(580.)), scale);
                assert!(!bar.hidden());
                assert!(bar.main_area().width + 1 >= pixels(280.).min(pixels(width - 16.)) as i32);
                assert_eq!(bar.edge().is_none(), width < 508.);
                assert_eq!(bar.owns(20.), width >= 508.);
                if width > 640. {
                    assert_eq!(bar.width(), 340.);
                }
                let mut right = 0;
                for (button, rect) in bar.compact_actions() {
                    assert!(width < 508. && rect.x >= right);
                    assert!(rect.y + rect.height <= bar.main_area().y);
                    right = rect.x + rect.width;
                    assert!(right <= pixels(width) as i32);
                    assert_eq!(
                        bar.button_at(
                            (rect.x + rect.width / 2).into(),
                            (rect.y + rect.height / 2).into()
                        ),
                        Some(button)
                    );
                }
                if (150.0..508.).contains(&width) {
                    assert!(
                        bar.compact_actions()
                            .any(|(button, _)| button == Button::Terminals)
                    );
                }
            }
        }
        bar.hide(true);
        for width in [320, 950] {
            bar.lay_out((width, 700), 1.);
            assert!(bar.edge().is_none());
            assert_eq!(bar.compact_actions().count(), 0);
        }
    }
}

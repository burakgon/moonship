//! How a window of its own is at first: like the one it opens from, but as
//! large as what it holds. Once it was closed it opens as it was left.
use super::*;

/// The least a window of its own opens at, in points.
const LEAST: (f64, f64) = (640., 480.);

/// What a person made of the two columns beside a window's card.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    /// Whether the list is put away, and how wide it is else.
    pub hidden: bool,
    pub width: f64,
    /// Whether the panel is open: none while that goes by the window's
    /// width. And how wide it is.
    pub panel: Option<bool>,
    pub panel_width: f64,
}

impl Bar {
    pub fn shape(&self) -> Shape {
        Shape { hidden: self.hidden, width: self.width, panel: self.panel_open, panel_width: self.panel_width }
    }

    pub fn take_shape(&mut self, shape: Shape) {
        self.set_width(shape.width);
        (self.panel_open, self.panel_width) = (shape.panel, Bar::remembered_panel(shape.panel_width));
        self.hide(shape.hidden);
    }

    /// The shape of a window that opens from this one: its list and its
    /// panel are as wide as here, and its panel is open or closed as here.
    /// The list of a workspace's is put away: there is one row in it.
    pub fn shape_for(&self, holds: &Holds) -> Shape {
        Shape { hidden: matches!(holds, Holds::Workspace(_)), panel: Some(self.panel_beside_work().is_some()), ..self.shape() }
    }

    /// How large a window opens from this one, in points: a project's as
    /// large as this one. In a workspace's the card is as large as here, so
    /// that no program in it has another size for the move.
    pub fn opens_at(&self, holds: &Holds) -> (f64, f64) {
        let (wide, high) = match holds {
            Holds::Workspace(_) => {
                let panel = self.panel_beside_work();
                let (edge, card) = (self.px(size::EDGE), self.card_beside(panel));
                (card.width + 2 * edge + panel.map_or(0, |panel| panel.width + edge), card.height + 2 * edge)
            }
            _ => (self.size.0 as i32, self.size.1 as i32),
        };
        let points = |pixels: i32| f64::from(pixels) / self.scale;
        (points(wide).max(LEAST.0), points(high).max(LEAST.1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A window over all, `size` points, and one of its own for `holds`
    /// that opens from it.
    fn opened(size: (usize, usize), holds: Holds, panel: Option<bool>) -> (Bar, Bar) {
        let scale = 2.;
        let mut main = Bar::new(Shared::default());
        main.panel_open = panel;
        main.set_width(300.);
        main.panel_width = 330.;
        main.lay_out((size.0 * 2, size.1 * 2), scale);
        let mut own = Bar::new(Shared::default()).holding(holds.clone());
        own.foot.on = false;
        own.take_shape(main.shape_for(&holds));
        let (wide, high) = main.opens_at(&holds);
        own.lay_out(((wide * scale) as usize, (high * scale) as usize), scale);
        (main, own)
    }

    #[test]
    fn a_workspaces_window_has_the_card_as_large_as_it_was_and_its_list_put_away() {
        for (size, panel) in [((1280, 800), Some(false)), ((1280, 800), Some(true)), ((1280, 800), None), ((2560, 1400), None), ((1000, 600), Some(true))] {
            let (main, own) = opened(size, Holds::Workspace("fix".into()), panel);
            let (there, here) = (main.card(), own.card());
            assert_eq!((here.width, here.height), (there.width, there.height), "{size:?} {panel:?}");
            assert_eq!(own.panel_beside().map(|panel| panel.width), main.panel_beside().map(|panel| panel.width), "{size:?} {panel:?}");
            assert!(!own.listed() && main.listed());
        }
        // One that would be too small to work in is larger.
        let (main, own) = opened((700, 420), Holds::Workspace("fix".into()), Some(false));
        assert_eq!(own.size, (640 * 2, 480 * 2));
        assert!(own.card().width > main.card().width);
    }

    #[test]
    fn a_projects_window_is_as_large_as_the_one_it_opens_from_with_its_list() {
        let (main, own) = opened((1280, 800), Holds::Project("/code/orbit".into()), Some(true));
        assert_eq!((own.size, own.width()), (main.size, 300.));
        assert!(own.listed());
        assert_eq!((own.card().x, own.card().width), (main.card().x, main.card().width));
        // The bar at the bottom is the main window's alone.
        assert_eq!(own.card().height, main.card().height + 2 * 30);
    }
}

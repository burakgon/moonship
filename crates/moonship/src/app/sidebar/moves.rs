//! A tab moved into a split, from its right-click menu (0.31): beside what
//! is in front, to its right or below it, or back among the tabs. Nothing
//! is started and nothing ends: a Terminal (a chat's too) joins the split
//! as a drag onto a pane does (`Request::Join`), a browser page stands
//! beside a Terminal as it does when dropped there, and back it is a tab
//! again (`Request::Tab`). The layout is the Core's, kept and restored as
//! every split is.
use super::*;

/// Where a tab goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    Right,
    Bottom,
    /// Out of its split, a tab of its own again.
    Tabs,
}

/// What a tab's menu offers to move it: each side, or why not; and whether
/// it stands in a split it can leave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moves {
    pub right: Result<(), &'static str>,
    pub bottom: Result<(), &'static str>,
    pub back: bool,
}

/// What a menu says of a workspace with nothing else to show.
pub const ALONE: &str = "There is no other tab to show beside it";
/// What it says where those beside it have other files.
pub const APART: &str = "The other tabs work in another folder";
/// Why a side is not offered: the tab stands on it already.
pub const THERE: &str = "It stands there already";

impl Bar {
    /// Where a pane stands in the main area now, where it is shown.
    fn pane_rect(&self, id: u32) -> Option<Rect> {
        self.shown.iter().find(|shown| shown.id == id).map(|shown| shown.part).or_else(|| self.browsers.slots.iter().find(|slot| slot.key == id).map(|slot| slot.frame))
    }

    /// The other tabs of the folder `id` is in, each by its panes: beside
    /// one of another branch it does not go.
    fn other_tabs(&self, id: u32) -> Vec<Vec<u32>> {
        self.workspace_tabs().into_iter().filter(|tab| !tab.contains(&id) && self.in_one_folder(id, tab[0])).collect()
    }

    /// The pane of `tab` a move goes beside: a Terminal, the one used last.
    fn beside_in(&self, tab: &[u32]) -> Option<u32> {
        let terminals: Vec<u32> = tab.iter().copied().filter(|&id| self.browsers.page(id).is_none()).collect();
        if terminals.is_empty() {
            return tab.first().copied();
        }
        Some(self.selection().filter(|id| terminals.contains(id)).or_else(|| self.projects.most_recent(&terminals)).unwrap_or(terminals[0]))
    }

    /// Whether `a` stands to the right of `b`, or below it.
    fn on_side(&self, a: u32, b: u32, side: To) -> bool {
        let (Some(a), Some(b)) = (self.pane_rect(a), self.pane_rect(b)) else { return false };
        let slack = (2. * self.scale).round() as i32;
        match side {
            To::Right => a.x + slack >= b.x + b.width,
            To::Bottom => a.y + slack >= b.y + b.height,
            To::Tabs => false,
        }
    }

    /// What the menu of tab `id` offers to move it.
    pub fn tab_moves(&self, id: u32) -> Moves {
        let split = self.split_of(id);
        if split.len() > 1 {
            // In a split: the side it is not on, and back among the tabs.
            let others: Vec<u32> = split.iter().copied().filter(|&other| other != id).collect();
            let on = |side| others.iter().any(|&other| self.on_side(id, other, side));
            let side = |side| if on(side) { Err(THERE) } else { Ok(()) };
            return Moves { right: side(To::Right), bottom: side(To::Bottom), back: true };
        }
        let alone = self.other_tabs(id).is_empty();
        // A page stands beside a Terminal: a workspace of pages alone has
        // none.
        let page_alone = self.browsers.page(id).is_some() && self.other_tabs(id).iter().flatten().all(|&other| self.browsers.page(other).is_some());
        let why = if alone {
            Err(if self.workspace_tabs().iter().all(|tab| tab.contains(&id)) { ALONE } else { APART })
        } else if self.is_elsewhere(id) {
            Err("This page is open in another window")
        } else if page_alone {
            Err("A page stands beside a Terminal, and this workspace has none")
        } else {
            Ok(())
        };
        Moves { right: why, bottom: why, back: false }
    }

    /// Moves tab `id` as `to` says: the requests for the Core, and what to
    /// show after. A pane on that side of what is in front becomes a tab
    /// of its own first: nothing is closed.
    pub fn move_tab(&mut self, id: u32, to: To) -> (Vec<Request>, Option<u32>) {
        let mut requests = Vec::new();
        let side = match to {
            To::Right => Side::Right,
            To::Bottom => Side::Down,
            To::Tabs => {
                let pages: Vec<u32> = self.split_of(id).into_iter().filter(|&other| other != id && self.browsers.page(other).is_some()).collect();
                match self.browsers.page(id) {
                    Some(_) => self.page_to_tab(id),
                    // Beside pages alone it has its own tab, a Helper too:
                    // they go to theirs.
                    None if pages.len() + 1 == self.split_of(id).len() => pages.into_iter().for_each(|page| self.page_to_tab(page)),
                    None => requests.push(Request::Tab { id, at: 0 }),
                }
                return (requests, Some(id));
            }
        };
        let split = self.split_of(id);
        // Beside: another pane of its own split, else the tab in front, or
        // where it is the one in front, the tab used before it.
        let target = if split.len() > 1 {
            let others: Vec<u32> = split.iter().copied().filter(|&other| other != id).collect();
            self.beside_in(&others)
        } else {
            let front = self.selection().map(|front| self.split_of(front)).filter(|tab| !tab.contains(&id) && tab.first().is_some_and(|&other| self.in_one_folder(id, other)));
            match front {
                Some(tab) => {
                    let target = self.beside_in(&tab);
                    // What stood on that side of it goes back to its tab.
                    if let Some(target) = target {
                        let there: Vec<u32> = tab.iter().copied().filter(|&other| other != target && self.on_side(other, target, to)).collect();
                        for other in there {
                            match self.browsers.page(other) {
                                Some(_) => self.page_to_tab(other),
                                None => requests.push(Request::Tab { id: other, at: 0 }),
                            }
                        }
                    }
                    target
                }
                None => {
                    let all: Vec<u32> = self.other_tabs(id).into_iter().flatten().collect();
                    let terminals: Vec<u32> = all.iter().copied().filter(|&other| self.browsers.page(other).is_none()).collect();
                    self.projects.most_recent(&terminals).or_else(|| terminals.first().copied()).or_else(|| all.first().copied())
                }
            }
        };
        let Some(target) = target else { return (requests, None) };
        match (self.browsers.page(id), self.browsers.page(target)) {
            // A page stands beside the Terminal.
            (Some(page), None) => {
                self.browsers.dock(page, Dock::Beside(target));
                self.browsers.set_side(page, Some(side));
                self.browsers.active = None;
                self.lay_out(self.size, self.scale);
                return (requests, Some(target));
            }
            // A Terminal beside a page: the page stands beside it instead,
            // on the other side, as a drop on a page does.
            (None, Some(page)) => {
                match self.browsers.host(target) {
                    Some(host) if host != id => requests.push(Request::Join { id, target: host, side: side_code(side) }),
                    Some(_) => {}
                    None => requests.push(Request::Tab { id, at: 0 }),
                }
                let opposite = if side == Side::Right { Side::Left } else { Side::Up };
                self.browsers.dock(page, Dock::Beside(id));
                self.browsers.set_side(page, Some(opposite));
                self.browsers.active = None;
            }
            (Some(_), Some(_)) => return (requests, None),
            (None, None) => {
                requests.push(Request::Join { id, target, side: side_code(side) });
                requests.push(Request::Focus { id });
            }
        }
        self.lay_out(self.size, self.scale);
        (requests, Some(id))
    }
}

//! A page in the window's middle (0.31): Pull Requests and Scheduled Tasks
//! stand in the work card's place, with the right panel put away, and not
//! as cards over the window. The sidebar stays, its row of the page lit; a
//! press there goes where it always goes, and leaves the page. One page
//! stands at a time, and Settings takes its place.
use super::*;

impl Viewer {
    /// The room a page in the middle has, in the window's pixels.
    pub(super) fn middle_room(&self) -> Rect {
        match &self.bar {
            Some(bar) => bar.middle(),
            None => Rect { x: 0, y: 0, width: self.size.0 as i32, height: self.size.1 as i32 },
        }
    }

    /// Whether a page stands in the middle.
    pub(super) fn middle_open(&self) -> bool {
        self.tasks_page.is_some() || self.pulls_page.is_some() || self.plugin_screen.page.is_some()
    }

    /// Tells the page in the middle what the window's own buttons take of
    /// its head: it has the strip's place.
    pub(super) fn clear_middle(&mut self) {
        let clear = self.bar.as_ref().map_or((0, 0), |bar| bar.frame_middle_room());
        if let Some(page) = &mut self.tasks_page {
            page.clear = clear;
        }
        if let Some(page) = &mut self.pulls_page {
            page.clear = clear;
        }
        if let Some(page) = &mut self.plugin_screen.page {
            page.clear = clear;
        }
    }

    /// Whether an event is the page's: a press, a move or a turn of the
    /// wheel in its room, and every other event while it stands. One
    /// outside it goes to the sidebar and the bar as always. A pointer that
    /// is held stays with what it was pressed on, wherever it goes: the
    /// sidebar's edge over the page, and a field of the page beside it.
    pub(super) fn for_middle(&mut self, event: &Event) -> bool {
        let room = self.middle_room();
        // Nor is what is done while the list lies over it.
        let under = self.bar.as_ref().is_some_and(Bar::peeking);
        match event {
            Event::Mouse(mouse) => {
                let within = !under && room.contains(mouse.x, mouse.y);
                match mouse.kind {
                    MouseKind::Down => self.middle_pressed = within,
                    MouseKind::Dragged | MouseKind::Up => return self.middle_pressed,
                    MouseKind::Moved => {}
                }
                within
            }
            Event::Scroll(scroll) => !under && room.contains(scroll.x, scroll.y),
            _ => true,
        }
    }

    /// Ends the page in the middle, whichever it is: what stood there
    /// before shows again, as it was.
    pub(super) fn close_middle(&mut self, view: View) {
        if !self.middle_open() {
            return;
        }
        self.tasks_page = None;
        self.pulls_page = None;
        self.plugin_screen = super::plugin_screen::ScreenCard::default();
        native::set_pointer(Pointer::Arrow);
        view.tool_tip(None);
        view.request_frame();
    }

    /// A surface other than a chat's own took the front: the card under a
    /// chat's name closes with it (0.31).
    pub(super) fn close_chat_cards(&mut self, view: View) {
        if self.talks.close_cards() {
            view.request_frame();
        }
    }
}

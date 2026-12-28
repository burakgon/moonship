//! Files and words dropped on the row of a conversation in the list: it opens
//! with them in its field, for the person to write what they are for. Nothing
//! is sent, and one that sleeps sleeps on.
use super::*;

/// Whoever waited longer for the conversation is told so.
const PATIENCE: Duration = Duration::from_secs(10);

/// What was dropped, until the conversation it is for is there to have it.
struct Waits {
    route: Connection,
    terminal: u32,
    items: Vec<Dropped>,
    since: Instant,
}

#[derive(Default)]
pub(super) struct RowDrops(Option<Waits>);

impl Viewer {
    /// Whether what is dropped was dropped on the list: on the row of a
    /// conversation it is for that. Nothing else there takes any, and says
    /// where it goes: it never goes unseen into what is in front.
    pub(super) fn list_takes(&mut self, view: View, event: &Event) -> bool {
        let Event::Drop { items, x, y } = event else { return false };
        let Some(bar) = self.bar.as_ref().filter(|bar| bar.owns(*x) && !self.chrome_blocked()) else { return false };
        match bar.conversation_at(*x, *y) {
            Some((computer, id)) => self.drop_on_row(view, &computer, id, items.clone()),
            None => self.toast_failed(view, "Drop it on the row of a conversation, or in its field."),
        }
        true
    }

    fn drop_on_row(&mut self, view: View, computer: &str, id: u32, items: Vec<Dropped>) {
        if let Some(there) = self.window_with(computer, id) {
            return self.lead(view, there, computer, move |there, view| {
                let computer = there.connection.name().to_owned();
                there.drop_on_row(view, &computer, id, items);
            });
        }
        let Some(route) = self.route_of(computer).filter(|route| !route.stale()) else { return self.no_answer(view, computer) };
        self.leave_front(view);
        self.visit_terminal(view, &route, id);
        self.row_drops.0 = Some(Waits { route, terminal: id, items, since: Instant::now() });
        view.waker().wake_after(PATIENCE + Duration::from_millis(1));
        self.tend_row_drops(view);
    }

    /// Gives what was dropped to its conversation once that is in front and
    /// takes something: in the field of its chat, else at the agent's prompt.
    pub(super) fn tend_row_drops(&mut self, view: View) {
        let Some(Waits { route, terminal, since, .. }) = &self.row_drops.0 else { return };
        let (id, late) = (*terminal, since.elapsed() >= PATIENCE);
        let there = self.connection.same(route) && self.bar.as_ref().and_then(Bar::selection) == Some(id);
        if !there {
            // The person went elsewhere, with nothing on its way: then it is
            // for nobody.
            if late || !self.front_on_its_way() {
                self.row_drops.0 = None;
            }
            return;
        }
        let Some(bar) = &self.bar else { return };
        let chat = self.talks.shows(&self.connection, bar, id) == Some(true);
        let pane = self.panes.iter().position(|pane| pane.id == id && lock(&pane.live).accepting().is_some());
        let takes = if chat { self.talks.ready(&self.connection, id) } else { pane.is_some() };
        if !takes {
            if late {
                self.row_drops.0 = None;
                self.toast_failed(view, "The conversation did not open. Drop it in its field once it is there.");
            }
            return;
        }
        let Some(Waits { items, .. }) = self.row_drops.0.take() else { return };
        if chat {
            if let Err(why) = self.talks.dropped(view, &self.connection, id, &items) {
                self.toast_failed(view, why);
            }
        } else if let Some(at) = pane {
            self.drop_into(view, at, items);
        }
        view.request_frame();
    }
}

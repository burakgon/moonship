//! What this window has of a project or a workspace, taken out for another
//! window and put into this one: all of it as it is, so that a person goes
//! on there where they were here, and nothing they wrote or have open is
//! lost on the way. Programs, tabs and splits are the Core's, and no part of
//! this.
use super::confirm::{Asked, Matter};
use super::*;
use crate::app::sidebar::{Goes, Holds};
use crate::app::voice as talking;

/// What a workspace has in a window, or all of a project: on its way to
/// another window, or back.
///
/// Whoever adds something to a window that is about a workspace gives it a
/// field here. It is taken apart by the names of all of them, so that none
/// can be left behind.
pub(in crate::app) struct Part {
    route: Connection,
    goes: Goes,
    /// What of it was in front, with the keys.
    front: bool,
    /// The Terminal whose program was told that it has them. Whoever takes
    /// this in is the one that tells it more.
    heard: Option<u32>,
    /// A question about a paste went with it: nothing was pasted.
    unpasted: bool,
    /// What was typed for its Terminals before their screens were there.
    typed: Vec<(u32, pane::Typed)>,
    bar: sidebar::parts::Part,
    trail: Vec<Spot>,
    talks: super::super::talk::Part,
    documents: documents::Part,
    shipping: shipping::Part,
    closings: closing::Part,
    takeback: takeback::Taking,
    stopping: Option<forms::Stopping>,
    writing: slash::Writing,
    carry: carry_on::Part,
    dropping: dropping::Dropping,
    sent_notes: Option<sent_notes::Sent>,
    opening: Option<projects::Opening>,
    /// What was sent to agents that slept, and waits for them.
    waiting: Vec<projects::Opening>,
    /// What goes to sleep or wakes yet, of a window that closes.
    sleeping: sleeping::Part,
    /// The repositories that are being added and taken out, of one that
    /// closes.
    repositories: repositories::Part,
    desk: actions::Part,
    starting: starting::Along,
    leaving: Vec<upkeep::Leaving>,
    explorer: explorer::Part,
    picked: browser_more::Picked,
    /// A link to another computer's server, and whether that is asked by
    /// HTTPS.
    linked: Option<(previews::Link, bool)>,
    voice: talking::Part,
    reads: Option<crate::app::aloud::Going>,
    pulls_begun: Vec<pulls_page::Begun>,
    /// Of no workspace, and only of a window that closes: what its pages of
    /// Settings still wait for, and a new computer not saved.
    left_pages: Vec<setting_card::Left>,
    computer_draft: Option<super::super::computers::Form>,
}

impl Part {
    /// The way to its computer, as the window that had it had it.
    pub(in crate::app) fn route(&self) -> &Connection {
        &self.route
    }

    /// Whether what one looked at is of it.
    pub(super) fn was_front(&self) -> bool {
        self.front
    }
}

impl Viewer {
    /// Takes out what this window has of what another `holds`, as that opens
    /// for it. What was written and is kept on the disk is there first.
    pub(super) fn take_part(&mut self, view: View, route: &Connection, holds: &Holds) -> Part {
        let goes = self.bar_of(route).map(|bar| bar.goes_to(holds)).unwrap_or_default();
        self.take_out(view, route, goes)
    }

    /// Takes out all that this window has, as it closes.
    pub(super) fn take_all(&mut self, view: View) -> Part {
        let route = self.connection.clone();
        let goes = self.bar.as_mut().map(|bar| bar.goes_to(&bar.window_holds().clone())).unwrap_or_default();
        self.take_out(view, &route, goes.with_all())
    }

    fn take_out(&mut self, view: View, route: &Connection, goes: Goes) -> Part {
        let here = self.connection.same(route);
        let front = here && self.bar.as_ref().and_then(Bar::selection).is_some_and(|key| goes.has(key));
        if self.renaming.as_ref().is_some_and(|renaming| here && match &renaming.what {
            Named::Tab(id) | Named::Row(id) => goes.has(*id),
            Named::Workspace(id) => goes.workspace(id),
            Named::There(..) => false,
        }) {
            self.keep_name(view);
        }
        if self.desk.page.as_ref().is_some_and(|page| here && goes.project(&page.root)) {
            self.close_actions_page(view);
        }
        let unpasted = self.withdraw_question(view, route, &goes);
        self.keep_shipping_words();
        let typed = if front { self.leave_panes(view, &goes) } else { Vec::new() };
        let bar = self.bar_of(route).map(|bar| bar.part(&goes)).unwrap_or_default();
        let pages = bar.pages();
        let trail = self.trail_of(route).map(|trail| trail.part(|spot| goes.has(spot.terminal))).unwrap_or_default();
        let draft = self.starting.draft();
        let starting = self.starting_part(view, route, &goes);
        let (opening, waiting) = self.opening_part(route, &goes, |id| starting.has(id));
        let into = |target: &talking::Target| match target {
            talking::Target::Chat(of, id) | talking::Target::Terminal(of, id) | talking::Target::Find(of, id) => of.same(route) && goes.has(*id),
            talking::Target::NewWork(id) => starting.writing() && draft == Some(*id),
            talking::Target::Field(..) | talking::Target::Test => false,
        };
        let part = Part {
            route: route.clone(),
            front,
            heard: self.heard.take_if(|id| here && goes.has(*id)),
            unpasted,
            typed,
            bar,
            trail,
            talks: self.talks.part(route, &goes, here),
            documents: self.documents_part(route, &goes),
            shipping: self.shipping_part(route, &goes),
            closings: self.closings_part(view, route, &goes, &pages),
            takeback: self.takeback.part(route, &goes),
            stopping: self.stopping.take_if(|stopping| stopping.goes(route, &goes)),
            writing: if here { self.writing.part(&goes) } else { Default::default() },
            carry: self.carry.part(route, &goes, opening.is_some()),
            dropping: self.dropping.part(route, &goes),
            sent_notes: self.sent_notes.take_if(|_| front),
            desk: self.desk.part(route, &goes),
            leaving: self.leaving_part(route, &goes),
            explorer: self.explorer.part(route, &goes),
            picked: self.browser_more.part(&goes, &pages),
            linked: self.linked.take_if(|link| front && link.of(route)).map(|link| (link, self.secure_previews)),
            voice: self.voice.part(into),
            reads: self.reader.aloud.part(|of, id| of.same(route) && goes.has(id)),
            pulls_begun: self.pulls_begun.extract_if(.., |begun| begun.goes(route, &goes)).collect(),
            left_pages: if goes.all() { std::mem::take(&mut self.left_pages) } else { Vec::new() },
            computer_draft: self.computer_draft.take_if(|_| goes.all()),
            sleeping: self.sleeping.part(&goes),
            repositories: self.repositories.part(&goes),
            opening,
            waiting,
            starting,
            goes,
        };
        view.request_frame();
        part
    }

    /// The Panes one looks at go: where each is read is kept with them, and
    /// what the pointer held is let go of. What was typed for them and waits.
    fn leave_panes(&mut self, view: View, goes: &Goes) -> Vec<(u32, pane::Typed)> {
        if self.agent_picker.is_some() {
            self.close_agent_picker(view);
        }
        if let Some(bar) = &mut self.bar {
            for pane in self.panes.iter().filter(|pane| goes.has(pane.id)) {
                bar.park_reading(pane.id, pane.reading_position());
            }
        }
        let typed = self.panes.extract_if(.., |pane| goes.has(pane.id)).filter_map(|mut pane| Some((pane.id, pane.take_typed()?))).collect();
        (self.pressed, self.held, self.link, self.context) = (None, None, None, None);
        self.marked = Default::default();
        self.foregrounds.clear();
        self.focused = 0;
        typed
    }

    /// A question about what goes is withdrawn, as Esc does: what it is
    /// about is asked for again where that is. Whether something was to be
    /// pasted.
    fn withdraw_question(&mut self, view: View, route: &Connection, goes: &Goes) -> bool {
        let here = self.connection.same(route);
        let Some(Asked { matter, .. }) = &self.confirmation else { return false };
        let pastes = matches!(matter, Matter::Paste { .. });
        let about = match matter {
            Matter::Paste { terminal: id, .. } | Matter::Form { id, .. } => here && goes.has(*id),
            Matter::Close { route: of, ids, .. } => of.same(route) && ids.iter().any(|&id| goes.has(id)),
            Matter::Rewind { route: of, terminal, .. } | Matter::SetUp { route: of, terminal } | Matter::Carry { route: of, terminal, .. } | Matter::SendHere { route: of, terminal, .. } | Matter::PlanOver { route: of, terminal, .. } | Matter::Sleep { route: of, id: terminal, .. } => of.same(route) && goes.has(*terminal),
            Matter::OtherAgent(other_agent::Other { route: of, terminal, .. }) | Matter::TaskGoes(other_agent::TaskGoes { route: of, terminal, .. }) => of.same(route) && goes.has(*terminal),
            Matter::Cross(crossing) => crossing.of(route, |id| goes.has(id)),
            Matter::Delete(deletion) => deletion.goes(route, goes),
            Matter::Ship(asking) => asking.connection.same(route) && goes.workspace(&asking.id),
            Matter::Keep(keeping) => keeping.route.same(route) && goes.workspace(&keeping.id),
            Matter::Quit | Matter::Device(_) | Matter::RemoveProject(_) | Matter::Remove(_) | Matter::Update { .. } | Matter::Browser(_) | Matter::ForgetKey(_) | Matter::RemovePhone(_) | Matter::ResetKeys | Matter::Again(_) | Matter::Mcp(_) | Matter::TakeOut(_) | Matter::DeleteConversation(..) | Matter::Fill(_) | Matter::Told => false,
        };
        if about {
            self.confirmation = None;
            view.request_frame();
        }
        about && pastes
    }

    /// Where one has been on a computer, in front here or not.
    fn trail_of(&mut self, route: &Connection) -> Option<&mut Trail<Spot>> {
        if self.connection.same(route) { Some(&mut self.trail) } else { self.fleet.trail_mut(route) }
    }

    /// The program of a Terminal heard from another window that it has the
    /// keys, and hears from this one alone from here on: each window has its
    /// own way to the Core, and what two of them say can come in either order.
    fn join_heard(&mut self, route: &Connection, heard: Option<u32>) {
        let Some(id) = heard else { return };
        let here = self.connection.same(route);
        if here && self.heard.is_none_or(|own| own == id) {
            self.heard = Some(id);
        } else if let Some(requests) = if here { Some(self.requests.clone()) } else { self.fleet.requests(route) } {
            let _ = requests.send((Request::Focused { id, focused: false }, None));
        }
    }

    /// Puts in what another window had, or this one. What was in front of it
    /// is so here where it was `asked` for, or where this window has nothing
    /// else to show; else it waits in its place, and what one looks at here
    /// stays. Whether something of it is in front.
    pub(super) fn put_part(&mut self, view: View, part: Part, asked: bool) -> bool {
        let Part {
            route,
            goes,
            front: _,
            heard,
            unpasted,
            typed,
            bar,
            trail,
            talks,
            documents,
            shipping,
            closings,
            takeback,
            stopping,
            writing,
            carry,
            dropping,
            sent_notes,
            opening,
            waiting,
            sleeping,
            repositories,
            desk,
            starting,
            leaving,
            explorer,
            picked,
            linked,
            voice,
            reads,
            pulls_begun,
            left_pages,
            computer_draft,
        } = part;
        // Its computer can be one this window has another way to by now, as
        // after its Core ended with every Terminal: what is of no Terminal is
        // there still.
        let known = self.bar_of(&route).is_some();
        let renewed = !known && self.connection.name() == route.name();
        let shows = self.bar.as_ref().and_then(Bar::selection);
        let busy = self.card_in_front() || self.middle_open() || self.writes() && !self.starting.gives_way();
        let free = !busy && shows.is_none_or(|key| goes.lists(key));
        let here = self.connection.same(&route) && (asked || free);
        if asked && here {
            self.clear_front(view);
        }

        self.join_heard(&route, heard);
        for page in bar.pages() {
            self.take_page(view, page);
        }
        let (mut turned, mut looked) = (Vec::new(), None);
        if known {
            if let Some(own) = self.bar_of(&route) {
                (turned, looked) = own.join(bar);
            }
        } else if renewed && let Some(own) = &mut self.bar {
            own.join(bar.without_terminals());
        } else {
            self.fleet.join_next(route.name(), bar);
        }
        if let Some(own) = self.trail_of(&route) {
            own.join(trail);
        }
        self.talks.join(view, talks);
        let looked = looked.filter(|_| here);
        let shown = looked.is_some();
        self.typed.extend(typed);
        if let Some(looked) = looked {
            self.look_at(view, looked.key);
            if let Some(bar) = &mut self.bar {
                bar.stand_as(looked);
            }
        }
        self.join_documents(view, documents, here);
        if renewed {
            self.carry_over();
        }
        // What is written for a commit is on the disk: another way to its
        // computer has its own of it.
        if known || !renewed {
            self.join_shipping(view, shipping, here);
        }
        let writes = here && starting.writing();
        self.join_starting(view, starting, here);
        self.join_closings(view, closings, &turned);
        self.takeback.join(takeback);
        self.stopping = stopping.or(self.stopping.take());
        self.writing.join(writing);
        self.carry.join(carry);
        self.dropping.join(dropping);
        self.sent_notes = sent_notes.map(|sent| sent.moved(view)).or(self.sent_notes.take());
        self.desk.join(desk);
        for leaving in leaving {
            self.take_leave(view, leaving);
        }
        self.explorer.join(explorer, here);
        self.browser_more.join(picked);
        self.open_waiting_elements(view);
        if let Some((link, secure)) = linked.filter(|_| here) {
            (self.linked, self.secure_previews) = (Some(link), secure);
        }
        self.voice.join(voice, &view.waker(), Instant::now());
        if let Some(reads) = reads {
            self.reader.aloud.begin(&view.waker());
            self.reader.aloud.join(reads, Instant::now());
        }
        self.pulls_begun.extend(pulls_begun);
        self.left_pages.extend(left_pages);
        self.computer_draft = computer_draft.or(self.computer_draft.take());
        // What was typed for a Terminal on its way is for that: where one
        // does not look at it, it is let go of as with any other press.
        match opening {
            Some(opening) if here => self.join_opening(view, opening, &turned),
            Some(opening) => self.leave_opening(view, opening),
            None => {}
        }
        self.join_waiting(view, waiting);
        self.sleeping.join(sleeping);
        self.repositories.join(repositories);
        if unpasted {
            self.tell_failure(view, "Window changed · nothing pasted");
        }
        self.place();
        view.request_frame();
        shown || writes
    }
}

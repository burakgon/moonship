//! The sign-in the card of the Agents page shows (ADR 0070), in the window:
//! the Terminal of the other computer that the agent's own program signs in
//! in, as a Pane with a way there of its own, and the page it leads to,
//! which opens in the person's own browser here. What is typed and pasted
//! goes to that program as to any Terminal's: none of it is read or kept.
use super::*;
use super::menu::{Menu, Offer};
use crate::app::agents::page_on;

/// The Terminal shown on the card, where it is, and the way there.
pub(super) struct SignIn {
    computer: String,
    way: Connection,
    pane: Pane,
}

impl Viewer {
    /// Has the card's Terminal shown while its sign-in goes, and takes in
    /// what came of it: called as the window wakes and before it draws.
    pub(super) fn tend_sign_in(&mut self, view: View) {
        let wanted = self.agents_card.as_ref().and_then(|card| {
            let (computer, id) = card.elsewhere_terminal()?;
            let way = card.sections.iter().find(|section| section.computer == computer)?.connection.clone();
            Some((computer, way, id))
        });
        let shows = |shown: &SignIn| wanted.as_ref().is_some_and(|(computer, way, id)| shown.computer == *computer && shown.way.same(way) && shown.pane.id == *id);
        if self.signing_in.is_some() != wanted.is_some() || !self.signing_in.as_ref().is_none_or(shows) {
            self.signing_in = wanted.and_then(|(computer, way, id)| self.show_sign_in(view, computer, way, id));
            view.request_frame();
        }
        let Some(card) = &mut self.agents_card else { return };
        card.elsewhere_cell(self.glyphs.cell);
        let Some(shown) = &mut self.signing_in else { return };
        let (changed, _) = shown.pane.woken(view);
        if card.elsewhere_away(lock(&shown.pane.live).away()) || changed {
            view.request_frame();
        }
        // The page its program printed opens once, by itself.
        let page = if card.elsewhere_wants_page() { page_on(&lock(&shown.pane.live).screen) } else { None };
        let opens = page.filter(|page| card.elsewhere_page(page.clone()));
        if let Some(r) = card.elsewhere_cells(self.size, self.glyphs.scale) {
            let colors = vt::Colors { foreground: self.theme.foreground, background: self.theme.background, cursor: self.theme.cursor };
            shown.pane.at = (r.x.max(0) as usize, r.y.max(0) as usize);
            shown.pane.fit((r.width.max(1) as usize, r.height.max(1) as usize), self.glyphs.cell, self.glyphs.scale, colors, true);
        }
        if let Some(page) = opens {
            self.open(&page);
        }
    }

    fn show_sign_in(&self, view: View, computer: String, way: Connection, id: u32) -> Option<SignIn> {
        let connection = way.clone();
        let (stream, live) = match pane::subscribe(id, &connection) {
            Ok(shown) => shown,
            Err(reason) => {
                eprintln!("moonship: cannot show terminal {id}: {reason}");
                return None;
            }
        };
        let (requests, queue) = mpsc::channel();
        let pane = Pane::new(id, live.clone(), requests, self.glyphs.cell, self.glyphs.scale);
        let (waker, replies) = (view.own_waker(), view.own_waker());
        // What is typed goes there on a way of its own: the window's leads
        // to the computer in front.
        std::thread::spawn(move || {
            let goes = || connection.reconnect(|| true);
            if let Some(writer) = connection.stream(false).ok().or_else(goes) {
                write(writer, &queue, connection.remote(), goes, || replies.wake());
            }
        });
        std::thread::spawn(move || pane::read(stream, id, &live, &waker));
        Some(SignIn { computer, way, pane })
    }

    /// An event for the card's Terminal: whether it was. Tab goes on to the
    /// card's buttons and Esc out of the Terminal, as with every field of
    /// the page; all else that is typed is its program's.
    pub(super) fn sign_in_event(&mut self, view: View, event: &Event) -> bool {
        let (size, scale, scrolls) = (self.size, self.glyphs.scale, self.sign_in_scrolls());
        let (Some(card), Some(shown)) = (&mut self.agents_card, &mut self.signing_in) else { return false };
        let types = card.elsewhere_types();
        let place = matches!(event, Event::Mouse(_) | Event::Scroll(_)).then(|| card.elsewhere_view(size, scale).zip(card.elsewhere_cells(size, scale))).flatten();
        let over = |x: f64, y: f64| place.is_some_and(|(view, cells)| view.contains(x, y) && cells.contains(x, y));
        match event {
            // Where a code is asked for, Ctrl+V is what a person presses,
            // and neither agent's program has a use for it there. The
            // menus' Paste, Ctrl+Shift+V, comes as any paste.
            #[cfg(not(target_os = "macos"))]
            Event::Key(key) if types && key.modifiers & modifiers::CONTROL != 0 && key.base.eq_ignore_ascii_case("v") => {
                if key.kind == Some(KeyKind::Down) && !key.repeat {
                    view.read_paste();
                }
            }
            Event::Key(key) if types && !matches!(key.code, TAB | ESCAPE) => {
                if shown.pane.key(key.clone()) {
                    shown.pane.leave_history(view);
                }
            }
            Event::Text(words) if types => shown.pane.send(words.clone().into_bytes()),
            // One line, as a code is: what goes round it on a clipboard
            // would send it off before it is seen.
            Event::Paste(words) if types => shown.pane.paste(words.trim().to_owned()),
            Event::Marked { .. } if types => {}
            Event::Copy if types => {
                if let Some(words) = shown.pane.selected() {
                    let _ = view.set_pasteboard_text(&words);
                }
            }
            Event::Scroll(scroll) if over(scroll.x, scroll.y) && scrolls => shown.pane.scroll(view, *scroll),
            Event::Mouse(mouse) => {
                let held = matches!(mouse.kind, MouseKind::Dragged | MouseKind::Up) && std::mem::take(&mut self.sign_in_held);
                if !held && !over(mouse.x, mouse.y) {
                    return false;
                }
                match mouse.kind {
                    // The same order as in every Terminal's menu; what is
                    // pasted from it is for this one.
                    MouseKind::Down if mouse.second() => {
                        card.elsewhere_typed();
                        let mut menu = Menu::new();
                        if let Some((_, uri)) = shown.pane.link_at(mouse.x, mouse.y) {
                            menu.add("Copy Link", Offer::Copy(uri));
                            menu.rule();
                        }
                        if let Some(words) = shown.pane.selected().filter(|words| !words.is_empty()) {
                            menu.add("Copy", Offer::Copy(words));
                        }
                        menu.paste();
                        self.offer_at(view, menu, None);
                        view.request_frame();
                        return true;
                    }
                    MouseKind::Down => {
                        card.elsewhere_typed();
                        self.sign_in_held = true;
                        // A press on the page's address opens it with the
                        // key held that opens a link in any Terminal.
                        if mouse.modifiers & LINK_MODIFIERS != 0
                            && let Some((_, uri)) = shown.pane.link_at(mouse.x, mouse.y)
                        {
                            self.sign_in_held = false;
                            self.open(&uri);
                            return true;
                        }
                    }
                    MouseKind::Dragged => self.sign_in_held = held,
                    MouseKind::Moved => {
                        native::set_pointer(Pointer::Text);
                        return true;
                    }
                    MouseKind::Up => {}
                }
                if let Some(shown) = &mut self.signing_in {
                    shown.pane.mouse(view, *mouse);
                }
            }
            _ => return false,
        }
        view.request_frame();
        true
    }

    /// Whether the card's Terminal has more than it shows: else the wheel
    /// is the card's.
    fn sign_in_scrolls(&self) -> bool {
        self.signing_in.as_ref().is_some_and(|shown| lock(&shown.pane.live).screen.history_total() > 0)
    }

    /// Draws its view, the frame's with number `at`, on the card, where the
    /// card has its cells and as far as they are in its sight.
    pub(super) fn draw_sign_in(&self, at: Option<usize>, over: &mut Vec<Mark<'_>>) {
        let (size, scale) = (self.size, self.glyphs.scale);
        let Some(card) = &self.agents_card else { return };
        if let (Some(at), Some(view)) = (at, card.elsewhere_view(size, scale)) {
            over.extend([Mark::Clip(Some(view)), Mark::View(at), Mark::Clip(None)]);
        }
    }

    /// Another computer the accounts of the card go to.
    pub(super) fn agents_elsewhere(&mut self, view: View, computer: &str) {
        if let Some(card) = &mut self.agents_card {
            card.elsewhere_to(computer);
            view.request_frame();
        }
    }
}

impl SignIn {
    pub(super) fn live(&self) -> pane::Shared {
        self.pane.live.clone()
    }

    pub(super) fn ready(&mut self, live: &pane::Live, view: View) -> bool {
        self.pane.ready(live, view) && !live.blank()
    }

    /// Its Terminal as the renderer draws it, `types` where the keys go to
    /// it.
    pub(super) fn view<'a>(&'a self, live: &'a pane::Live, types: bool) -> super::super::renderer::View<'a> {
        let mut view = self.pane.view(live, ("", 0));
        (view.focused, view.cursor) = (types, view.cursor && types);
        view
    }

    pub(super) fn drawn(&mut self, live: &pane::Live) {
        self.pane.drawn(live);
    }
}

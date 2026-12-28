//! What a chat's field asks of the window (0.29): a command of Moonship's
//! that the window does, a menu of the field's own, a file to read; and
//! Add to Chat, which quotes what is selected anywhere in the field of the
//! chat it is about.

use super::menu::{Menu, Offer};
use super::*;
use crate::app::projects::way;
use crate::app::talk::{Fill, Quote};

/// How long a browser page is given to tell what is selected on it.
const PAGE_WAIT: Duration = Duration::from_secs(3);

/// What a page answers: its bytes, or why there are none.
type Answer = mpsc::Receiver<Result<Vec<u8>, String>>;

/// A quote of a browser page on its way: the Terminal whose workspace the
/// page is of, and the page's answer. And one of a Terminal's rows that are
/// not all in sight: the Terminal, and the Core's answer.
#[derive(Default)]
pub(super) struct Writing {
    coming: Option<(u32, Answer)>,
    rows: Option<(u32, mpsc::Receiver<(Request, Reply)>)>,
}

impl Writing {
    /// Takes out what is on its way to a chat that goes to another window.
    pub(super) fn part(&mut self, goes: &sidebar::Goes) -> Writing {
        Writing { coming: self.coming.take_if(|(near, _)| goes.has(*near)), rows: self.rows.take_if(|(id, _)| goes.has(*id)) }
    }

    pub(super) fn join(&mut self, part: Writing) {
        let Writing { coming, rows } = part;
        self.coming = coming.or(self.coming.take());
        self.rows = rows.or(self.rows.take());
    }
}

impl Viewer {
    /// A command typed in a chat that the window does. Another part
    /// registers its own in `talk/slash.rs` and does it here, by its name.
    pub(super) fn slash(&mut self, view: View, terminal: u32, name: &str, words: &str) {
        match name {
            "/resume" => self.handle(view, Event::Command(Command::ResumeConversation as isize)),
            // Taking back's (`window/takeback.rs`). No chat offers them
            // before its program says it can.
            "/fork" => self.fork_conversation(view, terminal),
            "/btw" | "/side" => self.side_question(view, terminal, name, words),
            _ => self.talks.warn(&self.connection, terminal, &format!("{name} is not a command here.")),
        }
    }

    /// A menu a chat asked for, under a place of its field or where the
    /// pointer is: a line with no title is a rule.
    pub(super) fn pick_menu(&mut self, view: View, terminal: u32, lines: Vec<(String, bool, String)>, under: Option<Rect>) {
        let mut menu = Menu::new();
        for (title, holds, key) in lines {
            match key.as_str() {
                // What the Edit menu has, of what is chosen here.
                "@copy" => menu.copy(),
                "@add-to-chat" => menu.keyed("Add to Chat", Offer::Command(Command::AddToChat), Command::AddToChat),
                _ if title.is_empty() => menu.rule(),
                // A choice that needs saying says what it does under its name.
                _ => {
                    let not = key == crate::app::talk::access::NOT;
                    match title.split_once('\n') {
                        Some((name, line)) => menu.choose_with(name, line, holds, Offer::Pick(terminal, key)),
                        None => menu.choose(title, holds, Offer::Pick(terminal, key)),
                    }
                    if not {
                        menu.off();
                    }
                }
            }
        }
        self.offer_at(view, menu, under);
        self.menu_in_lines();
    }

    /// A long paste of a field, read as the system opens a text file.
    pub(super) fn read_kept(&mut self, path: &str) {
        if self.control {
            self.links_opened.push(path.to_owned());
            return;
        }
        if let Err(reason) = native::open_url(&super::links::address_of(path)) {
            eprintln!("moonship: {reason}");
        }
    }

    /// Add to Chat: what is selected in front, quoted in the field of the
    /// chat it is about: the chat itself, or the chat of its workspace
    /// looked at last.
    pub(super) fn add_to_chat(&mut self, view: View) {
        let Some(bar) = &self.bar else { return };
        let focus = bar.terminal_in_front();
        // Where files go by repository one is named by the way to it from the
        // folder its agent works in: its path alone can be another's.
        let named = |near: u32, folder: &str, path: String| {
            let agents = self.chat_beside(near).and_then(|chat| bar.works_in(chat));
            let way = agents.filter(|_| bar.projects.workspace(near).is_some_and(|ws| ws.by_repository())).map(|agents| way(agents, folder));
            way.filter(|way| !way.is_empty()).map_or(path.clone(), |way| format!("{way}/{path}"))
        };
        let found: Result<(Quote, u32), &str> = if let Some(changes) = &self.changes {
            let near = focus.unwrap_or(changes.home.terminal);
            changes.chat_quote().map(|(from, text)| (Quote { from: named(near, &changes.home.folder, from), text, code: Some("diff".into()), ..Quote::default() }, near)).ok_or("Select lines of the diff to add them to a chat.")
        } else if let Some(f) = self.files.as_ref().filter(|f| !f.terminal_focus) {
            f.chat_quote().map(|(from, text, code)| (Quote { from: named(f.id, &f.folder, from), text, code: Some(code), ..Quote::default() }, f.id)).ok_or("Select something in the file to add it to a chat.")
        } else if self.starting.writing() {
            Err("Select something to add it to a chat.")
        } else if let Some(key) = bar.browsers.selection() {
            let (page, near) = (bar.browsers.page(key), bar.browsers.opener(key).or(focus));
            match (page, near) {
                (Some(page), Some(near)) => return self.quote_page(view, page, near),
                _ => Err("Select words on the page to add them to a chat."),
            }
        } else if let Some((id, quote)) = focus.filter(|&id| self.talks.covers(&self.connection, bar, id)).and_then(|id| Some((id, self.talks.glance_quote(&self.connection, id)?))) {
            // Of the file over the chat, which goes: the field is seen again.
            if quote.is_some() {
                self.talks.end_glance(&self.connection, id);
            }
            quote.map(|quote| (quote, id)).ok_or("Select something in the file to add it to a chat.")
        } else if let Some(id) = focus.filter(|&id| self.talks.covers(&self.connection, bar, id)) {
            let from = self.talks.state(&self.connection, id).and_then(|(agent, _)| agents::Agent::named(&agent)).map_or_else(|| bar.name(id).into_owned(), |agent| agent.title().to_owned());
            self.talks.selected(&self.connection, id).filter(|t| !t.trim().is_empty()).map(|text| (Quote { from, text, ..Quote::default() }, id)).ok_or("Select words of the chat to quote them in its message.")
        } else if let Some(id) = focus {
            let pane = self.panes.get(self.focused).filter(|pane| pane.id == id);
            if let Some(request) = pane.filter(|pane| !pane.selects_all()).and_then(Pane::selects_beyond) {
                let (tell, told) = mpsc::channel();
                let _ = self.requests.send((request, Some(Asker::Reply(tell))));
                self.writing.rows = Some((id, told));
                return;
            }
            let text = pane.and_then(Pane::selected).filter(|t| !t.trim().is_empty());
            text.map(|text| (Quote { from: bar.name(id).into_owned(), text, code: Some(String::new()), ..Quote::default() }, id)).ok_or("Select text in the Terminal to add it to a chat.")
        } else {
            Err("Select something to add it to a chat.")
        };
        match found {
            Ok((quote, near)) => self.quote_in_chat(view, near, quote),
            Err(why) => self.tell_failure(view, why),
        }
    }

    /// What the Core told of a Terminal's rows selected out of sight, once it
    /// has: quoted, or what is in sight of them where it could not.
    pub(super) fn take_rows_quote(&mut self, view: View) {
        let Some((id, told)) = &self.writing.rows else { return };
        let (id, told) = (*id, told.try_recv());
        if matches!(told, Err(mpsc::TryRecvError::Empty)) {
            return;
        }
        self.writing.rows = None;
        let text = match told {
            Ok((_, Reply::Text { text })) => Some(text),
            _ => self.panes.iter().find(|pane| pane.id == id).and_then(Pane::selected),
        };
        match (text.filter(|text| !text.trim().is_empty()), &self.bar) {
            (Some(text), Some(bar)) => {
                let quote = Quote { from: bar.name(id).into_owned(), text, code: Some(String::new()), ..Quote::default() };
                self.quote_in_chat(view, id, quote);
            }
            _ => self.tell_failure(view, "Select text in the Terminal to add it to a chat."),
        }
    }

    /// Puts a quote in the field of the chat beside Terminal `near`, and
    /// brings that chat in front with the keys.
    fn quote_in_chat(&mut self, view: View, near: u32, quote: Quote) {
        let Some(target) = self.chat_beside(near) else {
            return self.tell_failure(view, "No chat in this workspace to add it to. Open an agent as a chat first.");
        };
        if self.panes.get(self.focused).is_none_or(|pane| pane.id != target) {
            self.set_aside();
            self.leave_document();
            self.look_at(view, target);
        }
        self.talks.fill(&self.connection, target, Fill::quote(quote));
        view.request_frame();
    }

    /// The chat a quote of Terminal `id` goes to: its own, or that of its
    /// workspace looked at last.
    fn chat_beside(&self, id: u32) -> Option<u32> {
        let bar = self.bar.as_ref()?;
        if self.talks.shows(&self.connection, bar, id) == Some(true) {
            return Some(id);
        }
        let mut here = bar.projects.workspace(id).map_or_else(|| vec![id], |ws| bar.open_in(ws).collect());
        bar.projects.latest_first(&mut here);
        here.into_iter().find(|&t| self.talks.shows(&self.connection, bar, t) == Some(true))
    }

    /// Asks a browser page what is selected on it; the answer comes back
    /// to `take_page_quote` without the window waiting for it.
    fn quote_page(&mut self, view: View, page: u32, near: u32) {
        if !desktop::browser::available() {
            return self.tell_failure(view, "The browser is not open here.");
        }
        match self.ask_page(view, page, near, "[String(getSelection()), location.href, document.title]", PAGE_WAIT) {
            Ok(answer) => self.writing.coming = Some((near, answer)),
            Err(reason) => self.tell_failure(view, &format!("The page could not be read ({reason}).")),
        }
    }

    /// Has a page run a script for Terminal `near`: what it answers comes
    /// with a wake, or why it did not within `wait`.
    pub(super) fn ask_page(&self, view: View, page: u32, near: u32, script: &str, wait: Duration) -> Result<mpsc::Receiver<Result<Vec<u8>, String>>, String> {
        let command = format!("eval\0{page}\0{script}");
        let (mine, theirs) = std::os::unix::net::UnixStream::pair().map_err(|e| e.to_string())?;
        desktop::browser::submit(self.page_computer(page), near, command.as_bytes(), theirs)?;
        let (tx, rx) = mpsc::channel();
        let waker = view.waker();
        let _ = std::thread::Builder::new().name("page-quote".into()).spawn(move || {
            let read = || -> Result<Vec<u8>, String> {
                let mut s = mine;
                s.set_read_timeout(Some(wait)).map_err(|e| e.to_string())?;
                let mut header = [0u8; 5];
                std::io::Read::read_exact(&mut s, &mut header).map_err(|_| "The page did not answer.".to_owned())?;
                let len = u32::from_be_bytes([header[1], header[2], header[3], header[4]]) as usize;
                if len > 4 << 20 {
                    return Err("That is too much to quote.".into());
                }
                let mut data = vec![0; len];
                std::io::Read::read_exact(&mut s, &mut data).map_err(|_| "The page did not answer.".to_owned())?;
                if header[0] != 0 {
                    return Err("The page could not be read.".into());
                }
                Ok(data)
            };
            if tx.send(read()).is_ok() {
                waker.wake();
            }
        });
        Ok(rx)
    }

    /// What a page said is selected on it, once it has: quoted, with its
    /// address.
    pub(super) fn take_page_quote(&mut self, view: View) {
        let Some((near, rx)) = &self.writing.coming else { return };
        let near = *near;
        let answer = match rx.try_recv() {
            Ok(answer) => answer,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("The page did not answer.".into()),
        };
        self.writing.coming = None;
        let told = answer.and_then(|bytes| crate::chat::js::J::parse(&String::from_utf8_lossy(&bytes)).ok_or_else(|| "The page could not be read.".to_owned()));
        match told {
            Ok(j) => {
                let parts = j.as_arr();
                let part = |n: usize| parts.get(n).and_then(|p| p.as_str()).unwrap_or_default().to_owned();
                let (text, address) = (part(0), part(1));
                if text.trim().is_empty() {
                    return self.tell_failure(view, "Select words on the page to add them to a chat.");
                }
                let from = if address.is_empty() { part(2) } else { address };
                self.quote_in_chat(view, near, Quote { from, text, ..Quote::default() });
            }
            Err(why) => self.tell_failure(view, &why),
        }
    }
}

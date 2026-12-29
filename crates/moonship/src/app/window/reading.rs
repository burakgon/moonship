//! What reading a conversation asks of the window: the chat head's "…",
//! which holds how chats show it, how much of an agent's work, how wide and
//! how large, and the agent's panels; and a conversation's new name.
use super::*;
use super::menu::{Menu, Offer, TalkDo};
use crate::app::talk::Read;

impl Viewer {
    /// The heads of the chats in a split, which stand as their Panes'
    /// lines: told to the Bar before it draws, so it leaves those lines to
    /// the chats and finds their crosses there. And whether the chat zoomed
    /// has a head, which says its name.
    pub(super) fn tell_chat_lines(&self, waiting: bool) {
        let Some(bar) = &self.bar else { return };
        let (talks, route, scale) = (&self.talks, &self.connection, self.glyphs.scale);
        let lines = if waiting { Vec::new() } else { talks.lines(route, bar, scale) };
        *bar.chat_lines.borrow_mut() = lines;
        let headed = |id: u32| talks.covers(route, bar, id) && talks.head_foot(route, bar, id, scale).is_some();
        bar.zoom_named.set(!waiting && bar.zoomed_pane().is_some_and(headed));
    }

    pub(super) fn reading_asks(&mut self, view: View, read: Read) {
        match read {
            Read::More(id, under) => {
                let mut menu = Menu::new();
                self.head_items(view, &mut menu, id);
                menu.end();
                self.offer_at(view, menu, Some(under));
            }
            // As T3 Code's MarkdownTable offers a table: words to paste
            // into a message, a file of values, cells of a spreadsheet, a
            // table of a mail, even columns for a chat app, a picture.
            Read::Table(table) => {
                let mut menu = Menu::new();
                menu.add("Copy as Markdown", Offer::Copy(table.markdown.clone()));
                menu.add("Copy as CSV", Offer::Copy(table.csv()));
                menu.add("Copy for a Spreadsheet", Offer::Copy(table.tabs()));
                menu.rule();
                menu.add("Copy for Mail and Documents", Offer::CopyWords(table.for_documents()));
                menu.add("Copy for Chat Apps", Offer::CopyWords(table.for_chats()));
                menu.add("Copy as Picture", Offer::CopyTable(table));
                self.offer_at(view, menu, None);
            }
            // The agent's panels, from the name of the one open (parity).
            Read::Panels(id, under, panels) => {
                let mut menu = Menu::new();
                for (of, words, open) in panels {
                    menu.choose(words, open, Offer::TalkDo(id, TalkDo::Panel(of)));
                }
                self.offer_at(view, menu, Some(under));
            }
            // What the card about a conversation shows, each ticked, and whether
            // it stays beside the chat.
            Read::Card(under) => {
                use crate::settings::card::Part;
                let (mut menu, card) = (Menu::new(), self.settings.about_card);
                for part in Part::ALL {
                    if part == Part::Beside {
                        menu.rule();
                    }
                    menu.choose(part.label(), card.has(part), Offer::Setting("about-card", card.turned(part).value()));
                }
                self.offer_at(view, menu, Some(under));
            }
            Read::Asides(id, under, asides) => {
                let mut menu = Menu::new();
                for other in &asides {
                    menu.add(other.called(), Offer::Kin(Box::new(other.clone())));
                }
                menu.rule();
                menu.sub("Bring Back", super::kin::back(id, &asides));
                self.offer_at(view, menu, Some(under));
            }
            // The name is its Terminal's: the tab, the list and the phones
            // show it too.
            Read::Rename(id, name) => {
                if self.bar.as_ref().is_some_and(|bar| bar.ids().contains(&id)) {
                    self.name_terminal(view, &self.connection.clone(), id, name);
                }
            }
        }
    }
}

impl Viewer {
    /// Which account answers in the chat of `id`, and what its plan has left
    /// (0.54): a press shows the plans.
    fn plan_item(&self, menu: &mut Menu, id: u32) {
        use crate::app::new_tab::{Told, left_of};
        use crate::usage::Problem;
        let Some(profile) = self.bar.as_ref().and_then(|bar| bar.profile_of(id)) else { return };
        let left = match self.connection.reading(&profile.id) {
            Some(Told::Left(usage, _)) => usage.windows.iter().map(|window| format!("{} {}% left", crate::app::agent_picker::short_name(window), left_of(window).0)).collect::<Vec<_>>().join(" · "),
            Some(Told::Problem(Problem::SignedOut)) => "Not signed in".to_owned(),
            _ => String::new(),
        };
        menu.add(profile.title.clone(), Offer::TalkDo(id, super::menu::TalkDo::Plans));
        // Whose it is, whatever it is called (0.55).
        let who = self.connection.who(profile);
        if !who.is_empty() {
            menu.line(&crate::app::text_field::visible(&who));
        }
        if !left.is_empty() {
            menu.line(&left);
        }
        menu.rule();
    }

    /// What the chat head's "…" offers (0.30): Find, what goes on from the
    /// chat, and what its program does to the conversation, each only
    /// where its agent can.
    fn head_items(&self, view: View, menu: &mut Menu, id: u32) {
        use crate::app::menus::Command;
        use super::menu::TalkDo;
        let route = &self.connection;
        self.plan_item(menu, id);
        // What has no project can go on in one.
        let loose = self.bar.as_ref().and_then(|bar| bar.workspace_of(id)).is_some_and(|ws| ws.temp);
        if loose && self.turn_item(menu, self.connection.name(), id) {
            menu.rule();
        }
        // Find in the chat, with its key.
        menu.keyed("Find…", Offer::TalkDo(id, TalkDo::Find), Command::Find);
        if self.talks.has_answer(route, id) && !self.talks.is_side(route, id) {
            if self.talks.can(route, id, "fork") {
                menu.add("Fork from the Last Answer", Offer::Takeback(id, Command::ForkConversation));
            }
            if self.talks.can(route, id, "side") {
                menu.add("Ask on the Side", Offer::Takeback(id, Command::AskOnTheSide));
            }
            self.agent_items(menu, id);
            self.account_items(menu, id);
            self.computer_items(view, menu, id);
            menu.add("Continue with Another Agent…", Offer::Takeback(id, Command::ContinueConversation));
        }
        if !loose {
            self.turn_item(menu, self.connection.name(), id);
        }
        self.kin_items(menu, id);
        // The same conversation in the agent's own program, where it has one,
        // as the tab's menu says it.
        if let Some(bar) = &self.bar
            && self.talks.forms(route, bar, id) == Some(true)
        {
            menu.keyed("Show Terminal", Offer::Show(id, false), Command::SwitchForm);
        }
        // For another agent to read it by, as its words name it in a message.
        if let Some(bar) = &self.bar
            && bar.projects.conversations
            && self.talks.has_answer(route, id)
        {
            menu.add("Copy Link", Offer::CopyOf(route.clone(), Box::new(super::kept::Which::Open(id)), super::kept::Part::Link));
        }
        if self.talks.can(route, id, "export") && self.talks.has_answer(route, id) {
            menu.add("Save as a Page…", Offer::TalkDo(id, TalkDo::Export { page: true }));
            menu.add("Save as Markdown…", Offer::TalkDo(id, TalkDo::Export { page: false }));
        }
        // What the agent's program does to the conversation itself.
        let (compact, clear) = (self.talks.can(route, id, "compact"), self.talks.can(route, id, "clear"));
        if compact || clear {
            menu.rule();
        }
        if compact {
            menu.add("Compact", Offer::TalkDo(id, TalkDo::Compact));
        }
        if clear {
            menu.add("New Conversation", Offer::TalkDo(id, TalkDo::Clear));
        }
        menu.rule();
        self.head_subs(menu, id);
    }

    /// The head's "…" ends with menus beside their rows: how much of the
    /// work shows, how wide the column is and how large its words are, as
    /// they are for every chat, and the agent's panels.
    fn head_subs(&self, menu: &mut Menu, id: u32) {
        let mut steps = Menu::new();
        for shows in crate::settings::Steps::ALL {
            steps.choose(shows.name(), shows == self.settings.steps, Offer::Setting("chat-steps", shows.word().into()));
        }
        // The way back for what "Hide … in Chats" of a row took out of sight.
        let hides = &self.settings.hides;
        if hides.told().is_some() {
            steps.rule();
            for kind in hides.all() {
                steps.add(format!("Show {} Again", kind.name()), Offer::Setting("chat-hides", hides.turned(kind).value()));
            }
        }
        menu.sub("Steps", steps);
        let mut width = Menu::new();
        for (name, wide) in crate::settings::CHAT_WIDTHS {
            width.choose(crate::app::settings_screen::chat_width_label(name), wide == self.settings.chat_width, Offer::Setting("chat-width", name.into()));
        }
        menu.sub("Width", width);
        let mut size = Menu::new();
        for (name, by, command) in [("Bigger", 1, Command::Bigger), ("Smaller", -1, Command::Smaller), ("Actual Size", 0, Command::ActualSize)] {
            size.keyed(name, Offer::TalkDo(id, TalkDo::Size(by)), command);
        }
        menu.sub("Text Size", size);
        let panels = self.talks.panels(&self.connection, id);
        if !panels.is_empty() {
            let mut agent = Menu::new();
            for (of, words, open) in panels {
                agent.choose(words, open, Offer::TalkDo(id, TalkDo::Panel(of)));
            }
            menu.sub("Agent", agent);
        }
    }
}

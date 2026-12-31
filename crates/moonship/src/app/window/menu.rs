//! The menus the list, the strip and a Pane show. Each item is kept with
//! what it does and the computer it was offered on: one chosen after that
//! computer, its row or its Terminal went does nothing.
use super::*;
use super::handing::Words;
use crate::app::changes;
use crate::app::computers::Choice;
use crate::app::shipping::{Step, Steps};
use crate::app::sidebar::{Action, Holds, Tab, documents::Action as Document, own_name::Shows};
use crate::app::talk::Hit;
use std::rc::Rc;

/// The keys that copy, as a menu's line shows them.
const COPY_KEY: &str = if cfg!(target_os = "linux") { "Ctrl+C" } else { "⌘C" };

/// The numbers of their items, beside the commands of the menu bar.
const FIRST: isize = 1 << 18;
const LAST: isize = (1 << 18) + 4095;

#[derive(Clone)]
pub(super) enum Offer {
    Command(Command),
    List(Action),
    /// What there is to do with a simulator or an emulator.
    Device(super::devices::Do),
    /// Another tab of a workspace, with its shell.
    Shell(String),
    Tab(Tab),
    /// A workspace that goes on from this one's branch.
    From(String),
    Pin(Vec<u32>, bool),
    Reveal(String),
    /// Another computer to be in front, from the menu of the computer
    /// button at the Sidebar's foot.
    GoTo(String),
    Rename(u32),
    /// Where its row of the list is.
    RenameRow(u32),
    RenameWorkspace(String),
    /// A row of the computer named first, which is not in front.
    RenameThere(String, crate::rows::Row),
    /// The conversation in a Terminal is to go on in a project: of the
    /// computer in front, or of another one by its name.
    Turn(u32),
    TurnThere(String, u32),
    /// Closes all that is open in a folder without a project: by its id.
    CloseRow(String),
    /// The same, or one conversation, of the computer named first.
    CloseThere(String, crate::rows::Row),
    /// Its folder and branch go with it, or it only leaves the list.
    Delete(String),
    /// The same of a workspace on the computer named first.
    DeleteThere(String, String),
    Beside(u32, u32),
    /// A tab moved into a split beside what is in front, or back among the
    /// tabs (0.31).
    MoveTab(u32, crate::app::sidebar::To),
    /// A file's or a pull request's tab beside the Terminal, or back.
    MoveDocument(u64, bool),
    /// An item shown that cannot be chosen now: it does nothing.
    Off,
    /// A Pane, a Helper or a browser page gets a tab of its own.
    Detach(u32),
    /// Agents to put to sleep, one alone after a question where it would
    /// lose something; agents to wake; and all quiet ones of a computer.
    Sleep(Vec<super::sleeping::Sleeper>, bool),
    Wake(Vec<super::sleeping::Sleeper>),
    SleepQuiet(String),
    Close(u32),
    /// All the Panes of a tab.
    CloseTab(Vec<u32>),
    /// A file goes beside the Terminal, or back to its tab.
    CloseDocument(u64),
    Copy(String),
    /// The same with its look, where that is more than its words.
    CopyWords(crate::app::talk::Copied),
    /// A table of a chat, as a picture.
    CopyTable(Rc<crate::app::talk::Table>),
    /// An Agent to give words to: a Terminal's, or a new one.
    Ask(u32, Rc<Words>),
    AskNew(agents::Agent, Rc<Words>),
    /// What a menu of the page new work starts on leads to.
    Work(crate::app::new_work::Do),
    /// One that could not be made leaves the list.
    Dismiss(u64),
    /// A name for a conversation, made of what was said in it.
    CallAnew(String, u32),
    /// Another step of a repository in front, by its id, or a look at it;
    /// and one for several of them.
    Step(String, Option<Step>),
    StepAll(crate::app::shipping::All),
    /// What there is to do with the diff in front.
    Review(changes::Offer),
    /// Of a changed file, after the id of its repository: its diff, itself,
    /// or its path.
    Diff(String, String),
    Changed(String, String),
    CopyPath(String, String),
    /// A file of this computer, where its folder shows it.
    ShowFile(String),
    /// These files are discarded, once the person says so.
    Discard(String, Vec<String>),
    /// One file of a conflict settled one way.
    Settle(String, String, &'static str),
    Preview(Rc<previews::Preview>, previews::Open),
    /// Whether development servers are asked by HTTPS.
    Secure(bool),
    /// A setting, and its value as the file says it.
    Setting(&'static str, String),
    /// Settings of talking written together: who hears and its model.
    Voice(Vec<(&'static str, String)>),
    /// What one who may hear wants before it is chosen, asked for next, a
    /// model in a menu where this one stood.
    VoiceWants(crate::app::voice::heard_by::Wants, Rect),
    /// A key for a service of another computer, typed next: the computer
    /// and the service.
    VoiceKey(String, String),
    /// A model deleted from this computer.
    VoiceDelete(String),
    /// The field of a model named by hand, by its place.
    VoiceTypeModel(u8),
    /// A model downloaded on another computer: its name, the model's id.
    VoiceRemoteDownload(String, String),
    /// What the file in front does of itself.
    File(crate::app::files::Item),
    /// Search keeps to the conversations of the project in front, or not.
    SearchHere(bool),
    /// What is done to a computer of the card, and the network its code is
    /// for.
    Computer(String, Choice),
    /// Add a Computer…, from the "…" of Computers and Phones.
    AddComputer,
    Network(usize),
    /// Something the browser does with a page, by its number.
    Page(u32, &'static str),
    /// A value of an option of the chat in a Terminal.
    Talk(u32, String, String),
    /// What a ⋯ of the Agents card does to a profile of a computer there.
    AgentChange(usize, String, crate::app::agents::Change),
    /// What the Agents page's head had no room for, from its "…".
    AgentsHead(&'static str),
    /// Update the agents of this computer alone, off the chevron beside
    /// Update N Agents.
    AgentsUpdate(String),
    /// The computer the accounts of the page's card go to.
    AgentsElsewhere(String),
    /// Moonship there is brought up to date.
    Moonship(String),
    /// What the menu of a row of the Agents page does, on that computer: as
    /// the button of its page.
    AgentRow(String, crate::app::agents::Spot),
    /// A choice of the Keyboard Shortcuts page's "…", or a filter of its
    /// tabs that had no room, by its word.
    Keys(&'static str),
    /// What the menu of a command's row there does to its keys.
    KeysOf(Command, super::shortcut_card::Keys),
    /// A chat's own: its form, and what its "…" did.
    TalkDo(u32, TalkDo),
    /// The conversation of a Terminal as a chat, or in its Terminal.
    Show(u32, bool),
    /// A conversation an agent keeps, to go on with as a chat or in a
    /// Terminal.
    Resume(Connection, crate::app::conversations::Conversation, bool),
    /// What one is called by, to be copied; and one to delete, once its
    /// person said so (`window/kept.rs`).
    CopyOf(Connection, Box<super::kept::Which>, super::kept::Part),
    DeleteConversation(Connection, crate::app::conversations::Conversation),
    /// A choice of the Scheduled Tasks page's form.
    TaskChoice(crate::app::tasks_page::S, String),
    /// Of a scheduled task's row in the Sidebar, by the task's id
    /// (`window/tasks_page.rs`).
    Task(String, &'static str),
    /// What a menu of a project's actions or of Open In does.
    Act(super::actions::Act),
    /// A workspace or a project of a computer in a window of its own, or
    /// back in the main one.
    Window(String, Holds, bool),
    /// What a menu of the page of a pull request does, in its word.
    Pull(String),
    /// A choice of a menu of a chat's field, by its key (0.29).
    Pick(u32, String),
    /// What goes on from the chat of a Terminal (0.29).
    Takeback(u32, Command),
    /// A link or a file of the chat of a Terminal, as a press on it.
    Said(u32, Hit),
    /// What a message's menu does to message `item` of the chat of a
    /// Terminal, in the word of the action (0.29, `window/of_message.rs`).
    Message(u32, String, String),
    /// A project pinned or archived, on its computer (0.31).
    ProjectFlag(String, String, &'static str, bool),
    /// What a menu of the browser's profiles, elements or a project's
    /// pages chose.
    Browser(super::browser_more::Do),
    /// What a menu of the MCP Servers page chose.
    Mcp(crate::app::mcp_page::Do),
    /// The Projects page on the project of a workspace, and its cleanup.
    ProjectPage(String),
    CleanUp(String),
    /// One more Git repository for a project: its computer and folder, and
    /// the repository's, or none to choose it first.
    AddRepository(String, String, Option<String>),
    /// One of its project's for a piece of work, by the work's row, the
    /// repository's id and its name.
    JoinRepository(String, String, String),
    /// The branch new work of a project starts from, chosen on the
    /// Projects page of a computer there.
    ProjectStart(usize, String, String),
    /// What new work of a project there starts with (`agent`) or where it
    /// goes (`place`), kept by its computer.
    ProjectDefault(usize, String, &'static str, String),
    /// A link of a chat or a Terminal, in the browser the item names.
    Link(u32, String, previews::Open),
    /// Of the panel's Changes (0.31): a choice of its menus for a
    /// repository, by its id, and an address on GitHub, opened as a press on
    /// a link opens it.
    Ship(String, crate::app::shipping::Pick),
    Web(String),
    /// A note of a project's store, gone to, resolved or taken back; the
    /// list of notes again with the resolved ones; and where the notes
    /// that wait go (0.31, `window/notes_menu.rs`).
    NoteGo(std::path::PathBuf, u64),
    NoteResolve(std::path::PathBuf, u64, bool),
    NotesResolved(std::path::PathBuf, Rect),
    NotesTo(u32, Option<std::path::PathBuf>, super::handing::NotesTo),
    /// A choice of the "…" of a project's page, by its word (0.31).
    ProjectMore(&'static str),
    /// All of the chat of a Terminal is to go on as another account of its
    /// agent, by that profile's id (0.52).
    CarryAs(u32, String),
    /// Another agent goes on in the same chat: by its profile, and its name
    /// (0.54).
    GoOnWith(u32, String, String),
    /// A scheduled task of a chat, by its id and its name: what to do.
    ChatTask(u32, String, String, &'static str),
    /// All of it is to go on on another computer, by its name, through that
    /// profile there (0.52).
    CarryTo(u32, String, String),
    /// Another conversation, which a chat came from or that came of it.
    Kin(Box<crate::app::talk::kin::Other>),
    /// What was said in one that came of the chat into its field, or, for
    /// none, what was said in the chat into that of the one it came from.
    Bring(u32, Option<Box<crate::app::talk::kin::Other>>),
}

/// What a chat's menu does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TalkDo {
    Find,
    CopyLast,
    Compact,
    Clear,
    /// A panel of the agent's own (0.29, `window/parity.rs`).
    Panel(&'static str),
    /// What the plans have left, the one of its account lit (0.54).
    Plans,
    /// The words of the chats larger or smaller by so many points, or as
    /// large as the settings say for none.
    Size(i8),
    /// All of it as one file: a page, or Markdown (0.52).
    Export { page: bool },
}

#[derive(Default)]
pub(super) struct Offers {
    computer: Option<Connection>,
    offers: Vec<Offer>,
}

impl Offers {
    pub(super) fn has(&self, one: impl Fn(&Offer) -> bool) -> bool {
        self.offers.iter().any(one)
    }
}

pub(super) struct Menu {
    items: Vec<MenuItem>,
    offers: Vec<Offer>,
    /// How items look beyond their words, by their place among the items.
    looks: Vec<(usize, floating::Look)>,
    /// What it is the menu of, over its items: drawn alone, not an item.
    caption: Option<String>,
    /// Its button ends a row: it opens with its right edge under the
    /// button's.
    end: bool,
}

/// How a menu's items look beyond their words is told by the methods after
/// `caption`: what each kind of menu needs, though not every menu yet uses
/// each.
impl Menu {
    pub(super) fn new() -> Self {
        Self { items: Vec::new(), offers: Vec::new(), looks: Vec::new(), caption: None, end: false }
    }

    /// Its button stands at the end of a row, as a head's "…": the menu
    /// opens with its right edge under the button's, over the page.
    pub(super) fn end(&mut self) {
        self.end = true;
    }

    /// What the menu is of, as a row's or a tab's name, in small dim type
    /// over its items.
    pub(super) fn caption(&mut self, name: &str) {
        let name = name.trim();
        self.caption = (!name.is_empty()).then(|| name.to_owned());
    }

    /// How the last item looks, to be told more.
    fn last_look(&mut self) -> Option<&mut floating::Look> {
        let at = self.items.len().checked_sub(1)?;
        if self.looks.last().is_none_or(|(of, _)| *of != at) {
            self.looks.push((at, floating::Look::default()));
        }
        self.looks.last_mut().map(|(_, look)| look)
    }

    /// The last item's icon, in the column before the words.
    pub(super) fn icon(&mut self, icon: crate::app::icons::Icon) {
        if let Some(look) = self.last_look() {
            look.icon = Some(icon);
        }
    }

    /// The last item stands for a project: its tile, in the column before
    /// the words. What holds has its tick at the end then.
    pub(super) fn tile(&mut self, tile: (String, usize)) {
        if let Some(look) = self.last_look() {
            look.tile = Some(tile);
        }
    }

    /// The last item stands for a profile of the browser: its mark, in the
    /// same place.
    pub(super) fn sign(&mut self, sign: crate::app::sidebar::page_profile::Sign) {
        if let Some(look) = self.last_look() {
            look.sign = Some(sign);
        }
    }

    /// The last item's key or value, dim at its right, as "⌘D" or "19:00".
    pub(super) fn key(&mut self, key: &str) {
        if let Some(look) = self.last_look() {
            look.key = Some(key.to_owned());
        }
    }

    /// The last item destroys something: in red.
    pub(super) fn danger(&mut self) {
        if let Some(look) = self.last_look() {
            look.danger = true;
        }
    }

    /// The last item, a choice that needs saying, says what it does under
    /// its name.
    pub(super) fn line(&mut self, line: &str) {
        if let Some(look) = self.last_look() {
            look.line = line.to_owned();
        }
    }

    /// The last item does a second thing too, written at its right as a
    /// link: as a note's "Resolve" (0.31).
    pub(super) fn aside(&mut self, words: &str, offer: Offer) {
        let number = FIRST + self.offers.len() as isize;
        self.offers.push(offer);
        if let Some(look) = self.last_look() {
            look.aside = Some((words.to_owned(), number));
        }
    }

    /// What the last item says under its name is a command it runs:
    /// written as commands are.
    pub(super) fn code(&mut self) {
        if let Some(look) = self.last_look() {
            look.code = true;
        }
    }

    /// Whether it has an item of these words.
    pub(super) fn has(&self, title: &str) -> bool {
        self.items.iter().any(|item| match item {
            MenuItem::Choice(words, _) | MenuItem::Chosen(words, _) => words == title,
            MenuItem::Command(words, ..) | MenuItem::Action(words, ..) => *words == title,
            _ => false,
        })
    }

    /// The last item is shown, not to be chosen now.
    pub(super) fn off(&mut self) {
        if let Some(look) = self.last_look() {
            look.off = true;
        }
    }

    /// An item that opens `sub` beside it, which may have some of its own.
    pub(super) fn sub(&mut self, title: impl Into<String>, sub: Menu) {
        let offset = self.offers.len() as isize;
        let Menu { mut items, mut looks, offers, .. } = sub;
        moved(&mut items, offset);
        let mut under = Vec::new();
        for (_, look) in &mut looks {
            if let Some((_, number)) = &mut look.aside {
                *number += offset;
            }
            if let Some((lines, items)) = &mut look.sub {
                crate::app::popup::moved(lines, offset);
                moved(items, offset);
                under.append(items);
            }
        }
        let lines = floating::lines(&items, &looks);
        items.append(&mut under);
        self.offers.extend(offers);
        self.items.push(MenuItem::Heading(title.into()));
        if let Some(look) = self.last_look() {
            look.sub = Some((lines, items));
        }
    }

    pub(super) fn add(&mut self, title: impl Into<String>, offer: Offer) {
        self.items.push(MenuItem::Choice(title.into(), FIRST + self.offers.len() as isize));
        self.offers.push(offer);
    }

    /// One of several, with a tick where it holds.
    pub(super) fn choose(&mut self, title: impl Into<String>, holds: bool, offer: Offer) {
        let (title, number) = (title.into(), FIRST + self.offers.len() as isize);
        self.items.push(if holds { MenuItem::Chosen(title, number) } else { MenuItem::Choice(title, number) });
        self.offers.push(offer);
    }

    /// What a diff offers: its ways ticked where they are on, with their
    /// keys; the notes under a heading of their own.
    fn offered(&mut self, offers: Vec<changes::Offered>, take: impl Fn(changes::Offer) -> Offer) {
        for offered in offers {
            if offered.rule {
                self.rule();
            }
            if let Some(heading) = offered.heading {
                self.heading(heading);
            }
            let offer = take(offered.offer);
            match offered.ticked {
                Some(on) => self.choose(offered.title, on, offer),
                None => self.add(offered.title, offer),
            }
            match (offered.offer, offered.key) {
                (changes::Offer::Find, _) => self.keys_of(Command::Find),
                (changes::Offer::DeleteNotes, _) => self.danger(),
                (changes::Offer::Notes(count @ 1..), _) => self.key(&count.to_string()),
                // GTK names no key that nothing is held with.
                (_, Some(("\r", 0))) if cfg!(target_os = "linux") => self.key("Enter"),
                (_, Some((key, held))) => self.key(&crate::app::popup::key_text(key, held)),
                _ => {}
            }
        }
    }

    /// One of several with a dim line under its title: what it runs.
    pub(super) fn choose_with(&mut self, title: &str, detail: &str, holds: bool, offer: Offer) {
        self.choose(format!("{title}{}{detail}", desktop::window::MENU_DETAIL), holds, offer);
    }

    /// One with a key of its place that never changes, as a page's of the
    /// browser.
    pub(super) fn command(&mut self, title: &'static str, offer: Offer, key: &'static str, held: usize) {
        self.items.push(MenuItem::Command(title, FIRST + self.offers.len() as isize, key, held));
        self.offers.push(offer);
    }

    /// One the menu bar has too: with the keys that command has now, and
    /// none where the person took them from it. Pressed while the menu is
    /// open they are this item's: they act on what the menu is of.
    pub(super) fn keyed(&mut self, title: impl Into<String>, offer: Offer, command: Command) {
        self.add(title, offer);
        self.keys_of(command);
    }

    /// The last item has the keys of a command of the menu bar.
    pub(super) fn keys_of(&mut self, command: Command) {
        let key = crate::app::shortcuts::label(command);
        if let Some(look) = self.last_look().filter(|_| !key.is_empty()) {
            look.key = Some(key);
            look.command = Some(command as isize);
        }
    }

    /// Go to Line, which has a key of the file's own until the person gives
    /// the command one.
    fn go_to_line(&mut self, offer: Offer) {
        self.keyed("Go to Line…", offer, Command::GoToLine);
        let own = file_key("Go to Line");
        if crate::app::shortcuts::label(Command::GoToLine).is_empty() && !own.is_empty() {
            self.key(&own);
        }
    }

    /// Whether it has no item yet.
    pub(super) fn is_empty(&self) -> bool {
        self.items.iter().all(|item| matches!(item, MenuItem::Separator))
    }

    /// A line that says something of the items under it; not chosen.
    pub(super) fn heading(&mut self, title: impl Into<String>) {
        self.items.push(MenuItem::Heading(title.into()));
    }

    pub(super) fn rule(&mut self) {
        if !matches!(self.items.last(), None | Some(MenuItem::Separator)) {
            self.items.push(MenuItem::Separator);
        }
    }

    /// Copy, as the Edit menu does it: what is selected where the keys are
    /// (0.29).
    pub(super) fn copy(&mut self) {
        self.items.push(MenuItem::Action("Copy", c"copy:", "", 0));
    }

    /// Paste, as the Edit menu does it, where the keys are.
    pub(super) fn paste(&mut self) {
        self.items.push(MenuItem::Action("Paste", c"paste:", "", 0));
    }
}

/// The items of a menu stand `by` numbers on, in another one.
fn moved(items: &mut [MenuItem], by: isize) {
    for item in items {
        if let MenuItem::Choice(_, number) | MenuItem::Chosen(_, number) | MenuItem::Command(_, number, ..) = item {
            *number += by;
        }
    }
}

pub(super) const REVEAL: &str = if cfg!(target_os = "macos") { "Show in Finder" } else { "Show in File Manager" };
pub(super) const COMMAND: usize = modifiers::COMMAND;
pub(super) const SHIFTED: usize = modifiers::COMMAND | modifiers::SHIFT;

impl Viewer {
    fn offer(&mut self, view: View, menu: Menu) {
        self.offer_at(view, menu, None);
    }

    /// The menu goes under a button, or where the pointer is: also where
    /// the button takes no room, as for a right press on a page's row.
    pub(super) fn offer_at(&mut self, view: View, mut menu: Menu, under: Option<Rect>) {
        let under = under.filter(|r| r.width > 0);
        while matches!(menu.items.last(), Some(MenuItem::Separator)) {
            menu.items.pop();
        }
        if menu.items.is_empty() {
            return;
        }
        self.offers = Offers { computer: Some(self.connection.clone()), offers: menu.offers };
        // Every menu is the one menu, drawn: under its button, or where the
        // pointer is.
        let mut lines = floating::lines(&menu.items, &menu.looks);
        if let Some(caption) = menu.caption.take() {
            lines.insert(0, crate::app::popup::Line::Caption(caption));
        }
        self.show_menu(view, lines, under);
        if let (true, Some(r)) = (menu.end, under) {
            self.menu_to_end(r);
        }
        if self.control {
            let mut items = menu.items;
            for (_, look) in menu.looks {
                if let Some((_, sub)) = look.sub {
                    items.extend(sub);
                }
            }
            self.context = Some(items);
        }
    }

    /// The model of a chat, with its effort, or its mode: the agent's own
    /// choices, the one that holds ticked.
    pub(super) fn talk_menu(&mut self, view: View, id: u32, option: &str, under: Rect) {
        let Some(state) = self.talks.options(&self.connection, id) else { return };
        let mut menu = Menu::new();
        let of = |name: &str| state.arr("options").iter().find(|o| o.str("id") == Some(name)).cloned();
        let names: &[&str] = if option == "model" { &["model", "effort", "thinking", "fast", "ultracode"] } else { &[option] };
        for name in names {
            let Some(o) = of(name) else { continue };
            menu.rule();
            if crate::app::talk::access::shut(&o) {
                continue;
            }
            // While no level was chosen the model's own holds (0.54).
            let own = o.str("own").filter(|_| *name == "effort");
            let value = o.str("value").filter(|value| !value.is_empty()).or(own).unwrap_or_default().to_owned();
            // Thinking is a switch with its key (0.30), where the agent
            // turns it on and off; so are Fast Mode and Ultracode.
            let switch = |v: &str| o.arr("choices").iter().any(|c| c.str("id") == Some(v));
            if switch("on") && switch("off") {
                let on = value != "off";
                menu.choose(o.str("name").unwrap_or(name), on, Offer::Talk(id, (*name).to_owned(), if on { "off" } else { "on" }.to_owned()));
                if *name == "thinking" {
                    menu.key(crate::app::talk::panels::THINKING_KEY);
                }
                continue;
            }
            for choice in o.arr("choices") {
                let (Some(choice_id), Some(title)) = (choice.str("id"), choice.str("name")) else { continue };
                let title = match choice.str("about") {
                    Some(about) if *name == "model" => format!("{title} — {about}"),
                    _ if *name == "mode" => crate::app::talk::access::named(title),
                    _ if own == Some(choice_id) => format!("{title} (Default)"),
                    _ => title.to_owned(),
                };
                menu.choose(title, choice_id == value, Offer::Talk(id, (*name).to_owned(), choice_id.to_owned()));
                // One that cannot be taken now says why.
                if let Some(why) = choice.str("why") {
                    menu.line(why);
                    menu.off();
                }
            }
        }
        self.offer_at(view, menu, Some(under));
        self.menu_in_lines();
    }

    pub(super) fn server_menu(&mut self, view: View, route: &Connection, server: crate::bridge::preview::Server, row: Rect) {
        let mut menu = Menu::new();
        let (preview, items) = self.preview_items(route, server);
        let (last, own): (Vec<_>, Vec<_>) = items.into_iter().partition(|how| *how == previews::Open::Stop);
        for how in own {
            menu.add(how.title(), Offer::Preview(preview.clone(), how));
        }
        menu.rule();
        menu.choose("Use HTTPS", self.secure_previews, Offer::Secure(!self.secure_previews));
        menu.rule();
        for how in last {
            menu.add(how.title(), Offer::Preview(preview.clone(), how));
        }
        self.offer_at(view, menu, Some(row));
    }

    /// Under the panel's button: the other steps that are possible now. Of
    /// a row with several repositories they are those of the one it names,
    /// and what can be done in several at once comes last.
    pub(super) fn steps_menu(&mut self, view: View, steps: Steps, under: Rect) {
        let mut menu = Menu::new();
        let Steps { of, name, list, all } = steps;
        menu.caption(name.as_deref().unwrap_or_default());
        // What throws away comes last, after Refresh, and is red.
        let throws = |step: &Option<(Step, String, String)>| matches!(step, Some((Step::Discard | Step::Delete, ..)));
        let (last, steps): (Vec<_>, Vec<_>) = list.into_iter().partition(throws);
        for step in steps {
            let Some((step, says, beside)) = step else {
                menu.rule();
                continue;
            };
            menu.add(says, Offer::Step(of.clone(), Some(step)));
            if !beside.is_empty() {
                menu.key(&beside);
            }
        }
        menu.rule();
        menu.add("Refresh", Offer::Step(of.clone(), None));
        menu.rule();
        for (step, says, _) in last.into_iter().flatten() {
            menu.add(says, Offer::Step(of.clone(), Some(step)));
            menu.danger();
        }
        menu.rule();
        for step in all {
            menu.add(step.says.clone(), Offer::StepAll(step));
        }
        menu.end();
        self.offer_at(view, menu, Some(under));
    }

    /// The ways to settle a file in conflict, under the one button its row
    /// had room for.
    pub(super) fn resolve_menu(&mut self, view: View, of: String, path: String, under: Rect) {
        let mut menu = Menu::new();
        for (title, how) in self.shipping.takes(&of, &path) {
            menu.add(title, Offer::Settle(of.clone(), path.clone(), how));
        }
        menu.end();
        self.offer_at(view, menu, Some(under));
    }

    /// What else there is to do with the diff in front, its notes apart.
    pub(super) fn review_menu(&mut self, view: View, under: Rect) {
        let Some(changes) = &self.changes else { return };
        let mut menu = Menu::new();
        menu.offered(changes.offers(), Offer::Review);
        menu.end();
        self.offer_at(view, menu, Some(under));
    }

    /// What a right press in a diff offers, of the lines chosen or of the
    /// file with this name: a review's, or a pull request's.
    pub(super) fn pressed_menu(&mut self, view: View, name: &str, offers: Vec<changes::Offered>, take: impl Fn(changes::Offer) -> Offer) {
        let mut menu = Menu::new();
        menu.caption(name);
        menu.offered(offers, take);
        self.offer(view, menu);
    }

    /// What a right click on a changed file of a repository offers.
    pub(super) fn change_menu(&mut self, view: View, of: String, path: String, gone: bool) {
        let mut menu = Menu::new();
        menu.caption(path.rsplit('/').next().unwrap_or(&path));
        if self.shipping.row_of(&of, &path).is_none_or(|(_, differs)| differs) {
            menu.add("Open Diff", Offer::Diff(of.clone(), path.clone()));
        }
        if !gone {
            menu.add("Open File", Offer::Changed(of.clone(), path.clone()));
        }
        menu.rule();
        // Stage or Unstage, as its row offers (`window/shipping.rs`), or how
        // its conflict is settled.
        self.staging_items(&mut menu, &of, &path);
        for (title, how) in self.shipping.resolutions(&of, &path) {
            menu.add(title, Offer::Settle(of.clone(), path.clone(), how));
        }
        menu.rule();
        menu.add("Copy Relative Path", Offer::Copy(path.clone()));
        menu.add("Copy Path", Offer::CopyPath(of.clone(), path.clone()));
        menu.rule();
        // One that is gone is nowhere to be shown or opened.
        if !gone && let Some(target) = self.target_in_front(&of, &path, None) {
            if !self.connection.remote() {
                menu.add(REVEAL, Offer::Reveal(target.path.clone()));
            }
            self.editor_items(&mut menu, target);
        }
        if let Some((title, files, loses)) = self.shipping.discards(&of, &path) {
            menu.rule();
            menu.add(title, Offer::Discard(of, files));
            if loses {
                menu.danger();
            }
        }
        self.offer(view, menu);
    }

    /// What else can be done with the file in front, under its "…": find
    /// in it and go to a line, with their keys; a note and who changed the
    /// line; its views where the head has no room for them; its path and
    /// reading it again; where else it shows. A right click on a picture has
    /// it at the pointer.
    pub(super) fn more_menu(&mut self, view: View, under: Option<Rect>) {
        use crate::app::files::Item;
        let mut menu = Menu::new();
        let Some(file) = self.files.as_deref() else { return };
        let items = file.items();
        let of = |kinds: &'static [Item]| items.iter().filter(move |(_, item, _)| kinds.contains(item));
        for &(title, item, _) in of(&[Item::CopyPicture]) {
            menu.add(title, Offer::File(item));
            menu.key(COPY_KEY);
        }
        menu.rule();
        for &(title, item, _) in of(&[Item::Find, Item::GoTo]) {
            match item {
                Item::Find => menu.keyed(title, Offer::File(item), Command::Find),
                _ => menu.go_to_line(Offer::File(item)),
            }
        }
        menu.rule();
        for &(title, item, _) in of(&[Item::Note, Item::Notes, Item::SendNotes, Item::Blame]) {
            use crate::app::line_notes::head;
            match item {
                Item::SendNotes => menu.add(head::send_words(&file.notes_head, false), Offer::File(item)),
                _ => menu.add(title, Offer::File(item)),
            }
            if item == Item::Notes && file.notes_head.unresolved > 0 {
                menu.key(&file.notes_head.unresolved.to_string());
            }
        }
        menu.rule();
        for &(title, item, shown) in of(&[Item::Source, Item::Both, Item::Preview, Item::Table]) {
            menu.choose(title, shown, Offer::File(item));
        }
        menu.rule();
        let places = file.places();
        if let Some((_, full)) = &places {
            menu.add("Copy Path", Offer::Copy(full.clone()));
            for &(title, item, _) in of(&[Item::Reload]) {
                menu.add(title, Offer::File(item));
            }
        }
        menu.rule();
        if let Some((_, full)) = places {
            if !self.connection.remote() {
                menu.add(REVEAL, Offer::Reveal(full));
            }
            if let Some(target) = self.file_target(file) {
                self.editor_items(&mut menu, target);
            }
        }
        menu.end();
        self.offer_at(view, menu, under);
    }

    /// What a control of the settings card chooses from.
    pub(super) fn settings_menu(&mut self, view: View, part: crate::app::settings_screen::Part, under: Rect) {
        match part {
            crate::app::settings_screen::Part::Model(i) => return self.voice_model_menu(view, i, None, under),
            crate::app::settings_screen::Part::HeardBy => return self.heard_by_menu(view, under),
            crate::app::settings_screen::Part::Microphone => return self.microphones_menu(view, under),
            _ => {}
        }
        let mut menu = Menu::new();
        for (title, holds, name, value) in self.settings_choices(part) {
            let line = self.settings_choice_line(part, &value);
            menu.choose(title, holds, Offer::Setting(name, value));
            if let Some(line) = line {
                menu.line(&line);
            }
        }
        self.offer_at(view, menu, Some(under));
        self.menu_of_a_setting(under);
    }

    /// What can be done to a computer of the card, under its "…".
    pub(super) fn computer_menu(&mut self, view: View, name: &str, under: Rect) {
        let Some(machine) = self.fleet.machines(&self.connection).into_iter().find(|m| m.name == name) else { return };
        let mut menu = Menu::new();
        let offer = |choice| Offer::Computer(name.to_owned(), choice);
        menu.add("Show", offer(Choice::Show));
        if let Some((Choice::Install, what)) = machine.choice() {
            menu.add(format!("{what} Moonship"), offer(Choice::Install));
        }
        menu.rule();
        self.quiet_item(&mut menu, name);
        let connected = machine.link.connected();
        menu.add(if connected { "Disconnect" } else { "Connect" }, offer(if connected { Choice::Disconnect } else { Choice::Connect }));
        menu.rule();
        menu.add("Edit…", offer(Choice::Edit));
        menu.rule();
        // It leaves this list; nothing on it is deleted.
        menu.add("Remove…", offer(Choice::Remove));
        self.offer_at(view, menu, Some(under));
    }

    /// The networks a phone can reach this computer on.
    pub(super) fn network_menu(&mut self, view: View, under: Rect) {
        let Some(card) = &self.computers else { return };
        let mut menu = Menu::new();
        for (at, (name, holds)) in card.networks().into_iter().enumerate() {
            menu.choose(name, holds, Offer::Network(at));
        }
        self.offer_at(view, menu, Some(under));
    }

    /// What a button opens when it is pressed: what goes in a new tab, or
    /// the tabs there is no room for.
    pub(super) fn press_menu(&mut self, view: View, button: Button) -> bool {
        let mut menu = Menu::new();
        match button {
            // What a new tab can be is in the agent picker, under it.
            Button::Add => {
                self.open_agent_picker(view);
                return true;
            }
            Button::More => {
                let Some(bar) = &self.bar else { return false };
                for (tab, title) in bar.more_tabs() {
                    let icon = bar.tab_icon(&tab, &self.theme);
                    menu.add(title, Offer::Tab(tab));
                    menu.icon(icon);
                }
            }
            // The pages of the browser whose tabs there is no room for.
            Button::BrowserMore => {
                let Some(bar) = &self.bar else { return false };
                for (key, title) in bar.more_pages() {
                    menu.add(title, Offer::Tab(Tab::Panes(vec![key])));
                    menu.icon(crate::app::icons::Icon::Browser);
                }
            }
            Button::PageMenu(key) => return self.page_menu(view, key),
            Button::PageProfile(key) => return self.page_profile_menu(view, key),
            Button::OwnName => match self.bar.as_ref().and_then(Bar::own_name) {
                Some(Shows::Row(row)) => menu = self.list_menu(row),
                Some(Shows::Heading(heading)) => menu = self.heading_menu(&heading),
                None => return false,
            },
            Button::Actions => return self.actions_menu(view),
            Button::Editors => return self.open_in_menu(view),
            Button::Folded => return self.folded_menu(view),
            Button::PageErrors(key) => return self.page_errors_menu(view, key),
            _ => return false,
        }
        let under = self.bar.as_ref().and_then(|bar| bar.button_rect(button));
        self.offer_at(view, menu, under);
        true
    }

    /// What a right click shows: on a row or a heading of the list, on a
    /// tab, the browser or one of its pages, the line over a Pane or a button
    /// of the strip, or on a Pane whose program does not take the mouse, or
    /// does with Shift held.
    pub(super) fn context_menu(&mut self, view: View, x: f64, y: f64, held: usize) -> bool {
        self.context = None;
        let Some(bar) = &self.bar else { return false };
        // Every project's heading has the project's menu, folded or not.
        if let Some(heading) = bar.heading_at(x, y) {
            let menu = self.heading_menu(&heading);
            self.offer(view, menu);
            return true;
        }
        if let Some(action) = bar.list_action_at(x, y) {
            let menu = self.list_menu(action);
            self.offer(view, menu);
            return true;
        }
        if bar.button_at(x, y) == Some(Button::OwnName) {
            return self.press_menu(view, Button::OwnName);
        }
        if let Some(Document::Select(key) | Document::Close(key)) = bar.document_at(x, y) {
            let menu = self.document_menu(key);
            self.offer(view, menu);
            return true;
        }
        // The browser by its tab, with the cross there, or by the free room of
        // its head.
        if bar.browser_tab_at(x, y) || bar.button_at(x, y).is_none() && bar.browser_at(x, y).is_some_and(|(_, whole)| whole) {
            let menu = self.browser_menu();
            self.offer(view, menu);
            return true;
        }
        // A cross is a part of what it closes, and the mark of a page's
        // sound a part of its tab.
        if let Some(Button::Close(id) | Button::PageSound(id)) = bar.button_at(x, y) {
            let menu = self.tab_menu(id, bar.tab_at(x, y).is_some());
            self.offer(view, menu);
            return true;
        }
        // Over the text of a file in front: what can be done with it.
        if let Some((chosen, notes)) = self.files.as_deref().and_then(|file| file.menu_at(x, y)) {
            let mut menu = Menu::new();
            if chosen {
                menu.copy();
            }
            menu.add("Select All", Offer::Command(Command::SelectAll));
            menu.rule();
            menu.keyed("Find…", Offer::Command(Command::Find), Command::Find);
            menu.go_to_line(Offer::Command(Command::GoToLine));
            menu.rule();
            if notes {
                menu.add("Add Note…", Offer::File(crate::app::files::Item::Note));
            }
            self.offer(view, menu);
            return true;
        }
        let mut menu = Menu::new();
        match self.target(x, y) {
            Some(Pressed::Tab { id, whole, .. }) => menu = self.tab_menu(id, whole),
            Some(Pressed::Pane(i)) => {
                let link = self.link_in(i, x, y).map(|(_, uri)| uri).filter(|uri| !uri.starts_with("moonship-helper:"));
                let Some(pane) = self.panes.get(i) else { return false };
                let modes = lock(&pane.live).screen.modes();
                let asleep = pane.asleep;
                if modes.mouse != vt::MouseTracking::None && held & modifiers::SHIFT == 0 && !asleep {
                    return false;
                }
                let (id, (selected, pastes)) = (pane.id, find_card::copies_and_pastes(pane));
                let quotable = selected && !pane.copying() && !pane.selects_all();
                if i != self.focused {
                    self.look_at(view, id);
                }
                // First what can be done with a link under the pointer.
                if let Some(uri) = link {
                    self.link_items(&mut menu, id, uri);
                    menu.rule();
                }
                if selected {
                    menu.copy();
                }
                // A sleeper takes nothing, and keeps what it said.
                if pastes && !asleep {
                    menu.paste();
                }
                menu.add("Select All", Offer::Command(Command::SelectAll));
                menu.rule();
                menu.keyed("Find…", Offer::Command(Command::Find), Command::Find);
                menu.keyed("Copy Mode", Offer::Command(Command::CopyMode), Command::CopyMode);
                if quotable {
                    menu.keyed("Add to Chat", Offer::Command(Command::AddToChat), Command::AddToChat);
                }
                menu.rule();
                if !asleep {
                    menu.keyed("Clear Scrollback", Offer::Command(Command::ClearScrollback), Command::ClearScrollback);
                    menu.rule();
                }
                self.beside_items(&mut menu, id);
                menu.rule();
                self.sleep_item(&mut menu, &[(self.connection.name().to_owned(), id)], 1);
                menu.keyed("Close", Offer::Close(id), Command::CloseTerminal);
            }
            _ => match self.bar.as_ref().and_then(|bar| bar.button_at(x, y)) {
                Some(Button::Run) => return self.actions_menu(view),
                Some(Button::OpenIn) => return self.open_in_menu(view),
                Some(Button::Folded) => return self.folded_menu(view),
                Some(button) => return self.press_menu(view, button),
                None => return false,
            },
        }
        self.offer(view, menu);
        true
    }

    /// Whom words can be given to, where the workspace does not have just
    /// one Agent, under the button that gives them. Whether there is any.
    pub(super) fn offer_agents(&mut self, view: View, running: &[u32], words: &Words) -> bool {
        let (mut menu, words) = (Menu::new(), Rc::new(words.clone()));
        let Some(bar) = &self.bar else { return false };
        for &id in running {
            menu.add(bar.name(id), Offer::Ask(id, words.clone()));
        }
        menu.rule();
        for agent in agents::AGENTS.into_iter().filter(|agent| self.connection.available(*agent)) {
            menu.add(format!("New {}", self.new_title(agent)), Offer::AskNew(agent, words.clone()));
        }
        let any = !menu.offers.is_empty();
        let under = self.button_pressed();
        self.offer_at(view, menu, under);
        any
    }

    fn beside_items(&self, menu: &mut Menu, id: u32) {
        menu.keyed("Split Right", Offer::Beside(id, 1), Command::NewPaneRight);
        menu.keyed("Split Down", Offer::Beside(id, 3), Command::NewPaneBelow);
    }

    /// Move to Right Split, Move to Bottom Split, Move Back to Tabs: what
    /// can be done says why where it cannot be (0.31).
    pub(super) fn move_items(&self, menu: &mut Menu, id: u32) {
        use crate::app::sidebar::To;
        let Some(bar) = &self.bar else { return };
        let moves = bar.tab_moves(id);
        for (title, to, can) in [("Move to Right Split", To::Right, moves.right), ("Move to Bottom Split", To::Bottom, moves.bottom)] {
            match can {
                // The side it stands on is not offered.
                Err(why) if why == crate::app::sidebar::THERE => {}
                Err(why) => {
                    menu.add(title, Offer::Off);
                    menu.off();
                    menu.line(why);
                }
                Ok(()) => menu.add(title, Offer::MoveTab(id, to)),
            }
        }
        if moves.back {
            menu.add("Move Back to Tabs", Offer::MoveTab(id, To::Tabs));
        }
    }

    fn tab_menu(&self, id: u32, whole: bool) -> Menu {
        let mut menu = Menu::new();
        let Some(bar) = &self.bar else { return menu };
        if bar.browsers.page(id).is_some() {
            return self.page_tab_menu(id);
        }
        self.tab_jobs(&mut menu, id, Offer::Rename(id));
        self.tab_end(&mut menu, id, whole, true);
        menu
    }

    /// What a tab's menu starts with: its name, then what it does itself.
    /// An agent's row has the same, renamed where its row is.
    fn tab_jobs(&self, menu: &mut Menu, id: u32, rename: Offer) {
        let Some(bar) = &self.bar else { return };
        menu.caption(&bar.name(id));
        // A conversation that has two forms shows in the other.
        let shows = self.talks.shows(&self.connection, bar, id);
        // What belongs to a tab (0.30): the agent's panels are on the line
        // above its field, and what goes on from a chat is in its head.
        match self.talks.forms(&self.connection, bar, id) {
            Some(true) => menu.keyed("Show Terminal", Offer::Show(id, false), Command::SwitchForm),
            Some(false) => menu.keyed("Show as Chat", Offer::Show(id, true), Command::SwitchForm),
            None => {}
        }
        menu.add("Rename…", rename);
        self.anew_item(menu, self.connection.name(), &crate::rows::Row::Terminal(id));
        // What an agent is told to ask or to read this one by.
        menu.add("Copy Terminal Number", Offer::Copy(id.to_string()));
        if shows == Some(true) {
            menu.add("Copy Last Answer", Offer::TalkDo(id, TalkDo::CopyLast));
        }
        if let Some(agent) = bar.agent_in(id).filter(|_| bar.projects.conversations) {
            self.copy_conversation_item(menu, &self.connection, &super::kept::Which::Open(id), agent.chat_name());
        }
        if bar.parent(id).is_some() {
            menu.add("Keep as Its Own Tab", Offer::Detach(id));
        }
    }

    /// What a tab's menu ends with: where it can go, whether its agent
    /// sleeps where the menu does not say that of all rows chosen, then
    /// Close.
    fn tab_end(&self, menu: &mut Menu, id: u32, whole: bool, sleeps: bool) {
        let Some(bar) = &self.bar else { return };
        menu.rule();
        // The tab moves into a split, or back (0.31): nothing is split off
        // it any more.
        self.move_items(menu, id);
        menu.rule();
        // ⌘W closes one Pane.
        let panes = bar.split_of(id);
        if sleeps {
            let agents = if whole { &panes[..] } else { &[id] };
            self.sleep_item(menu, &agents.iter().map(|&id| (self.connection.name().to_owned(), id)).collect::<Vec<_>>(), 1);
        }
        if whole && panes.len() > 1 {
            menu.add("Close", Offer::CloseTab(panes));
        } else {
            menu.keyed("Close", Offer::Close(id), Command::CloseTerminal);
        }
    }

    /// The menu of an open file's tab, with the words of the tree's, or of
    /// the review's.
    fn document_menu(&self, key: u64) -> Menu {
        let mut menu = Menu::new();
        if self.bar.is_none() {
            return menu;
        }
        let front = self.files.as_deref().filter(|file| file.tab == key);
        if let Some(file) = front.or_else(|| self.editors.file(key)) {
            if let Some((path, _)) = file.places() {
                menu.caption(path.rsplit('/').next().unwrap_or(&path));
            }
            self.document_moves(&mut menu, key);
            if let Some((path, full)) = file.places() {
                menu.rule();
                menu.add("Copy Relative Path", Offer::Copy(path));
                menu.add("Copy Path", Offer::Copy(full.clone()));
                menu.rule();
                if !self.connection.remote() {
                    menu.add(REVEAL, Offer::Reveal(full));
                }
                if let Some(target) = self.file_target(file) {
                    self.editor_items(&mut menu, target);
                }
            }
            menu.rule();
        } else {
            // A pull request's tab, or a review's.
            self.document_moves(&mut menu, key);
            menu.rule();
        }
        menu.keyed("Close", Offer::CloseDocument(key), Command::CloseTerminal);
        menu
    }

    /// A file's or a pull request's tab stands beside the Terminal at its
    /// right, as the window has always shown one, or back among the tabs;
    /// it never goes below one, and a review takes the whole width and
    /// goes nowhere. What it can never do is not offered.
    fn document_moves(&self, menu: &mut Menu, key: u64) {
        let Some(bar) = &self.bar else { return };
        let Some(document) = bar.open_documents().iter().find(|document| document.key == key) else { return };
        if document.review {
            return;
        }
        if document.active && bar.file_dock().is_some() {
            menu.add("Move Back to Tabs", Offer::MoveDocument(key, false));
        } else if bar.can_dock_file() {
            menu.add("Move to Right Split", Offer::MoveDocument(key, true));
        } else {
            menu.add("Move to Right Split", Offer::Off);
            menu.off();
            menu.line("It stands beside a Terminal, and there is none in sight or no room");
        }
    }

    fn list_menu(&self, action: Action) -> Menu {
        let mut menu = Menu::new();
        let Some(bar) = &self.bar else { return menu };
        // One of several rows chosen together has what is done with them all.
        let row = match &action {
            Action::Open { computer, workspace, .. } | Action::Work { computer, workspace } => Some((computer, crate::rows::Row::Workspace(workspace.clone()))),
            Action::Agent { computer, terminal } => Some((computer, crate::rows::Row::Terminal(*terminal))),
            _ => None,
        };
        if let Some((computer, row)) = row.and_then(|(computer, row)| Some((computer, bar.row_for(computer, row)?)))
            && self.rows_for(Some((computer.clone(), row.clone()))).len() > 1
        {
            self.tidy_items(&mut menu, computer, row, None);
            return menu;
        }
        match action {
            // The rest of what a row's computer can do is known once it is in
            // front.
            ref away @ (Action::Open { ref computer, ref workspace, .. } | Action::Work { ref computer, ref workspace }) if *computer != self.connection.name() => {
                let row = crate::rows::Row::Workspace(workspace.clone());
                menu.caption(&bar.row_words(computer, &row));
                menu.add("Open", Offer::List(away.clone()));
                self.far_rename_item(&mut menu, computer, workspace);
                self.anew_item(&mut menu, computer, &row);
                if let Some(shell) = self.turnable_in(computer, workspace) {
                    self.turn_item(&mut menu, computer, shell);
                }
                self.tidy_items(&mut menu, computer, row, None);
                menu.rule();
                self.far_window_items(&mut menu, computer, workspace);
                self.far_remove_item(&mut menu, computer, workspace);
            }
            Action::Open { computer, workspace, .. } | Action::Work { computer, workspace } => {
                let Some(ws) = bar.projects.workspaces.iter().find(|ws| ws.id == workspace) else { return menu };
                // A folder without a project has a menu of its own: nothing
                // branches from it, and it has no settings and nothing to
                // delete.
                if ws.temp {
                    return self.loose_menu(ws);
                }
                // The project's own folder is its heading: the project's
                // menu.
                if ws.main() {
                    return self.heading_project_menu(ws, &computer);
                }
                return self.workspace_menu(ws, &computer);
            }
            Action::Add { computer, project } => menu.add("New Work…", Offer::List(Action::Add { computer, project })),
            Action::Project { computer, project, .. } if project.is_empty() => menu.add("New Work…", Offer::List(Action::Temp(computer))),
            Action::Temp(computer) => menu.add("New Work…", Offer::List(Action::Temp(computer))),
            // A named row under the list goes, and comes back in Settings
            // (0.30).
            ref named if let Some(page) = crate::app::sidebar::named::Page::of(named) => {
                let mut rows = self.settings.sidebar_rows;
                rows[page as usize] = false;
                menu.add("Hide from Sidebar", Offer::Setting("sidebar-rows", crate::settings::sidebar_rows_value(rows)));
            }
            Action::Task(index) => return self.task_row_menu(index),
            Action::Starting(id) => {
                menu.add("Try Again…", Offer::List(Action::Starting(id)));
                menu.add("Dismiss", Offer::Dismiss(id));
            }
            // As its tab has it, renamed where its row is, with what holds
            // of the row before where it can go. Without a project it has
            // what is done with its folder too.
            Action::Agent { computer, terminal } if computer == self.connection.name() => {
                let folder = bar.workspace_of(terminal).filter(|ws| ws.temp);
                self.tab_jobs(&mut menu, terminal, Offer::RenameRow(terminal));
                self.turn_item(&mut menu, &computer, terminal);
                // One that was pinned, as on a phone, is let go here too.
                let unpin = bar.pinned(terminal).then(|| ("Unpin", Offer::Pin(vec![terminal], false)));
                let several = self.tidy_items(&mut menu, &computer, crate::rows::Row::Terminal(terminal), unpin);
                if let Some(ws) = folder {
                    self.loose_items(&mut menu, ws);
                }
                self.tab_end(&mut menu, terminal, false, !several);
            }
            Action::Agent { computer, terminal } => {
                let row = crate::rows::Row::Terminal(terminal);
                menu.caption(&bar.row_words(&computer, &row));
                menu.add("Open", Offer::List(Action::Agent { computer: computer.clone(), terminal }));
                self.far_item(&mut menu, &computer, "Rename…", Offer::RenameThere(computer.clone(), row.clone()));
                self.anew_item(&mut menu, &computer, &row);
                self.turn_item(&mut menu, &computer, terminal);
                let several = self.tidy_items(&mut menu, &computer, row.clone(), None);
                menu.rule();
                if !several {
                    self.sleep_item(&mut menu, &[(computer.clone(), terminal)], 1);
                }
                self.far_item(&mut menu, &computer, "Close", Offer::CloseThere(computer.clone(), row));
            }
            Action::Helper { computer, terminal } => {
                let here = computer == self.connection.name();
                if here {
                    menu.caption(&bar.name(terminal));
                }
                menu.add("Open", Offer::List(Action::Helper { computer: computer.clone(), terminal }));
                if !here {
                    menu.rule();
                    self.far_item(&mut menu, &computer, "Close", Offer::CloseThere(computer.clone(), crate::rows::Row::Terminal(terminal)));
                } else {
                    menu.add("Keep as Its Own Tab", Offer::Detach(terminal));
                    menu.rule();
                    menu.keyed("Close", Offer::Close(terminal), Command::CloseTerminal);
                }
            }
            // The computer button at the foot: the same menu at the pointer.
            Action::Computers => return self.computers_menu(),
            _ => {}
        }
        menu
    }

    /// Whether an event was the choice of an item of such a menu.
    pub(super) fn menu_input(&mut self, view: View, event: &Event) -> bool {
        let Event::Command(number) = event else { return false };
        if !(FIRST..=LAST).contains(number) {
            return false;
        }
        let chosen = std::mem::take(&mut self.offers);
        self.context = None;
        self.close_menu(view);
        let current = chosen.computer.is_some_and(|computer| computer.same(&self.connection));
        if let Some(offer) = chosen.offers.into_iter().nth((number - FIRST) as usize).filter(|_| current) {
            self.take_offer(view, offer);
            view.request_frame();
        }
        true
    }

    pub(super) fn take_offer(&mut self, view: View, offer: Offer) {
        let Some(offer) = self.offer_led_away(view, offer) else { return };
        // What it opens or leads to comes in front of a file or a review, as
        // what a command of the menu bar opens does.
        let opens = matches!(
            &offer,
            Offer::Shell(_) | Offer::Tab(Tab::Panes(_)) | Offer::From(_) | Offer::Rename(_) | Offer::Beside(..)
        );
        if opens {
            // And of a page, with New Work among them unless it is what
            // opens: what is written on it is there the next time.
            match &offer {
                Offer::From(_) => self.close_middle(view),
                _ => self.leave_pages(view),
            }
            self.set_aside();
        }
        let there = |id: &u32| self.bar.as_ref().is_some_and(|bar| bar.ids().contains(id));
        match offer {
            Offer::Act(act) => self.take_act(view, act),
            Offer::Device(what) => self.device_do(view, what),
            Offer::Window(computer, holds, main) => self.open_apart(view, &computer, holds, main),
            Offer::Command(command) => self.handle(view, Event::Command(command as isize)),
            Offer::Sleep(agents, alone) => {
                self.put_to_sleep(view, &agents, alone);
                self.let_go_of_rows(view);
            }
            Offer::Wake(agents) => {
                self.wake_agents(view, &agents);
                self.let_go_of_rows(view);
            }
            Offer::SleepQuiet(computer) => self.sleep_quiet(view, &computer),
            Offer::List(action) => self.list_action(view, action),
            Offer::Shell(workspace) => self.open_workspace_tab(view, workspace),
            Offer::Resume(route, conversation, chat) => {
                self.put_search_away(view);
                if !route.same(&self.connection) && !self.activate(view, route.name(), None) {
                    return self.no_answer(view, route.name());
                }
                self.resume_conversation(view, route, conversation, Some(chat));
            }
            Offer::CopyOf(route, which, part) => self.copy_of(view, route, *which, part),
            Offer::DeleteConversation(route, conversation) => self.ask_to_delete_conversation(view, route, conversation),
            Offer::Tab(Tab::Panes(ids)) => {
                let ids: Vec<_> = ids.into_iter().filter(there).collect();
                if !ids.is_empty() && let Some(id) = self.bar.as_ref().map(|bar| bar.tab_choice(&ids)) {
                    self.look_at(view, id);
                }
            }
            Offer::Tab(Tab::File(key)) => self.show_document(view, key),
            Offer::From(workspace) => self.new_workspace(view, &workspace),
            Offer::ProjectFlag(computer, root, key, on) => self.project_flag(view, &computer, &root, key, on),
            Offer::ProjectPage(workspace) => self.open_project_of(view, &workspace),
            Offer::CleanUp(workspace) => self.clean_up_project_of(view, &workspace),
            Offer::AddRepository(computer, root, folder) => self.add_repository(view, &computer, &root, folder),
            Offer::JoinRepository(row, id, name) => self.join_repository(view, row, id, name),
            Offer::ProjectStart(section, folder, branch) => self.project_start(view, section, &folder, branch),
            Offer::ProjectDefault(section, root, key, value) => self.project_default(view, section, &root, key, &value),
            Offer::ProjectMore(word) => self.project_more(view, word),
            Offer::Work(what) => self.page_does(view, what),
            Offer::Dismiss(id) => self.dismiss_start(view, id),
            Offer::CallAnew(computer, terminal) => self.call_anew(view, &computer, terminal),
            Offer::Step(of, step) => self.take_step(view, &of, step),
            Offer::StepAll(all) => self.take_step_for_all(view, all),
            Offer::Ship(of, pick) => self.ship_pick(view, &of, pick),
            Offer::Web(address) => self.open_link(view, None, &address),
            Offer::Review(offer) => {
                if let Some(changes) = &mut self.changes {
                    let outcome = changes.take_offer(view, offer);
                    self.review_outcome(view, outcome);
                }
            }
            Offer::Diff(of, path) => self.open_change(view, &of, Some(changes::Shown::File(path)), ""),
            Offer::Changed(of, path) => self.open_changed_file(view, &of, path),
            Offer::ShowFile(path) => self.show_file(&path),
            Offer::CopyPath(of, path) => self.copy_changed_path(view, &of, &path),
            Offer::Discard(of, files) => self.discard_changes(view, &of, files),
            Offer::Settle(of, path, how) => self.settle_conflict(view, &of, path, how),
            Offer::Preview(preview, how) => {
                if how != previews::Open::Stop {
                    self.put_search_away(view);
                }
                self.open_preview(view, &preview, how);
            }
            Offer::Secure(secure) => self.secure_previews = secure,
            Offer::Talk(id, option, value) => self.talks.choose(&self.connection, id, &option, &value),
            Offer::AgentChange(section, id, change) => self.agent_change(view, section, id, change),
            Offer::AgentsHead(word) => self.agents_head(view, word),
            Offer::AgentsUpdate(computer) => self.agents_update(view, &computer),
            Offer::AgentsElsewhere(computer) => self.agents_elsewhere(view, &computer),
            Offer::Moonship(computer) => self.update_moonship(view, vec![computer]),
            Offer::AgentRow(computer, spot) => self.agents_row(view, &computer, spot),
            Offer::Keys(word) => self.keys_more(view, word),
            Offer::KeysOf(command, what) => self.keys_of_row(view, command, what),
            Offer::TaskChoice(which, value) => self.task_choice(view, which, &value),
            Offer::Task(id, what) => self.task_row_do(view, id, what),
            Offer::Pull(word) => self.pull_pick(view, &word),
            Offer::TalkDo(id, what) => self.talk_do(view, id, what),
            Offer::Takeback(id, command) => self.takeback_for(view, id, command),
            Offer::Kin(other) => self.go_to_kin(view, *other),
            Offer::Bring(id, other) => self.bring_from(view, id, other.as_deref()),
            Offer::CarryAs(id, to) => self.ask_carry(view, id, &to, false, None),
            Offer::GoOnWith(id, to, name) => self.go_on_with(view, id, to, name),
            Offer::ChatTask(id, task, name, act) => self.chat_task(view, id, task, &name, act),
            Offer::CarryTo(id, to, profile) => self.ask_crossing(view, id, &to, &profile, false),
            Offer::Show(id, chat) => self.show_form(view, id, chat),
            Offer::Setting(name, value) => drop(self.write_setting(view, name, &value)),
            Offer::Voice(writes) => {
                for (name, value) in writes {
                    if self.write_setting(view, name, &value).is_err() {
                        break;
                    }
                }
            }
            Offer::VoiceWants(wants, under) => self.voice_wants(view, wants, under),
            Offer::VoiceKey(computer, service) => self.voice_remote_key(view, computer, service),
            Offer::VoiceDelete(id) => self.voice_delete(view, &id),
            Offer::VoiceRemoteDownload(computer, id) => self.voice_remote_download(view, computer, id),
            Offer::VoiceTypeModel(i) => {
                let now = crate::app::settings_screen::Now { settings: &self.settings, chosen: self.remembered };
                if let Some(card) = &mut self.screen {
                    card.type_model(i, &now, self.size, self.glyphs.scale);
                }
            }
            Offer::File(item) => {
                use crate::app::files::Outcome;
                match self.files.as_deref_mut().map(|file| file.choose(view, item)) {
                    // The notes have a menu of their own, or go to an agent.
                    Some(Outcome::Notes(press)) => self.notes_pressed(view, press),
                    Some(Outcome::Picture(file)) => self.copy_picture(view, file),
                    _ => {}
                }
            }
            Offer::SearchHere(here) => {
                if let Some(finder) = &mut self.finding {
                    finder.keep_to(view, here);
                }
            }
            Offer::Pin(ids, pinned) => {
                for id in ids.into_iter().filter(there) {
                    let _ = self.requests.send((Request::Pin { id, pinned }, None));
                }
            }
            Offer::Reveal(folder) => self.reveal(&folder),
            Offer::GoTo(name) => self.go_to_computer(view, name, computers::Then::Show),
            Offer::Computer(name, choice) => self.computer_choice(view, name, choice),
            Offer::AddComputer => self.open_add_computer(view),
            Offer::Network(at) => {
                if let Some(card) = &mut self.computers {
                    card.choose_network(at);
                }
            }
            offer @ Offer::Page(..) => self.page_offer(view, offer),
            Offer::Browser(what) => self.browser_offer(view, what),
            Offer::Mcp(what) => self.mcp_offer(view, what),
            Offer::Close(id) => self.close(view, id),
            Offer::CloseTab(ids) => {
                let ids: Vec<_> = ids.into_iter().filter(there).collect();
                self.ask_to_close(&ids);
            }
            Offer::CloseDocument(key) => self.document_action(view, Document::Close(key)),
            Offer::Copy(text) => self.copy_and_say(view, &text),
            Offer::CopyWords(copied) => self.say_copied(view, copied.put(view)),
            Offer::CopyTable(table) => self.copy_table(view, &table),
            Offer::Link(id, uri, how) => self.open_link_in(view, Some(id), &uri, how),
            Offer::NoteGo(..) | Offer::NoteResolve(..) | Offer::NotesResolved(..) | Offer::NotesTo(..) => self.take_notes_offer(view, offer),
            Offer::Ask(id, words) if there(&id) => self.hand(view, id, (*words).clone()),
            Offer::AskNew(agent, words) => self.hand_to_new(view, agent, (*words).clone()),
            Offer::Rename(id) if there(&id) => self.start_rename(view, Named::Tab(id)),
            Offer::RenameRow(id) if there(&id) => self.start_rename(view, Named::Row(id)),
            Offer::RenameWorkspace(id) => self.rename_workspace(view, id),
            Offer::RenameThere(computer, row) => self.rename_there(view, computer, row),
            Offer::Turn(id) if there(&id) => self.turn_into_project(view, id, None),
            Offer::TurnThere(computer, id) => self.turn_there(view, computer, id),
            Offer::CloseRow(id) => self.close_row(view, &id),
            Offer::CloseThere(computer, row) => self.close_there(view, &computer, row),
            Offer::Delete(id) => self.delete_workspace(view, &id),
            Offer::DeleteThere(computer, id) => self.go_to_computer(view, computer, computers::Then::Delete(id)),
            Offer::Beside(id, side) if there(&id) => self.open_beside(view, id, side),
            Offer::MoveTab(id, to) if self.bar.as_ref().is_some_and(|bar| bar.has_terminal(id)) => {
                let Some(bar) = &mut self.bar else { return };
                let (requests, shown) = bar.move_tab(id, to);
                for request in requests {
                    let _ = self.requests.send((request, None));
                }
                // From its agent's row a page can be in front.
                if let Some(id) = shown {
                    self.leave_pages(view);
                    self.look_at(view, id);
                }
                view.request_frame();
            }
            Offer::MoveDocument(key, beside) => self.move_document(view, key, beside),
            Offer::Detach(id) if there(&id) => {
                let _ = self.requests.send((Request::Tab { id, at: 0 }, None));
            }
            Offer::Pick(id, key) => {
                self.talks.picked(view, &self.connection, id, &key);
                self.chat_wants(view);
                view.request_frame();
            }
            Offer::Said(id, hit) => {
                let route = self.connection.clone();
                self.talks.press_hit(view, &route, id, &hit);
                self.chat_wants(view);
            }
            Offer::Message(id, item, action) => self.message_action(view, id, &item, &action),
            _ => {}
        }
    }

    /// Closes a Terminal, asking first if that would end a program's work,
    /// or a browser page.
    pub(super) fn close(&mut self, view: View, id: u32) {
        if self.close_page(view, id) {
            return;
        }
        if self.bar.as_ref().is_some_and(|bar| bar.ids().contains(&id)) {
            self.ask_to_close(&[id]);
        }
    }

    /// Shows a folder or a file where the system shows files.
    pub(super) fn reveal(&mut self, path: &str) {
        let path = PathBuf::from(path);
        if self.control {
            self.opened = Some(path);
            return;
        }
        let _ = std::thread::Builder::new().name("reveal".into()).spawn(move || {
            let mut command = std::process::Command::new(if cfg!(target_os = "macos") { "/usr/bin/open" } else { "xdg-open" });
            if cfg!(target_os = "macos") {
                command.arg("-R").arg(path);
            } else {
                command.arg(if path.is_dir() { path.as_path() } else { path.parent().unwrap_or(&path) });
            }
            let _ = command.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
        });
    }
}

impl Viewer {
    /// An agent starts as `form` says, a chat or in a Terminal, where that
    /// was chosen for it: the next ones open so too, by the setting,
    /// written as any other.
    pub(super) fn keep_open_as(&mut self, view: View, form: Option<bool>) {
        if let Some(chat) = form.filter(|chat| *chat != self.settings.chat) {
            let _ = self.write_setting(view, "agents-open-as", if chat { "chat" } else { "terminal" });
        }
    }

    /// What a chat's menu chose.
    fn talk_do(&mut self, view: View, id: u32, what: TalkDo) {
        match what {
            TalkDo::Find => {
                if self.bar.as_ref().is_some_and(|bar| bar.selection() != Some(id)) {
                    self.look_at(view, id);
                }
                self.handle(view, Event::Command(Command::Find as isize));
            }
            TalkDo::CopyLast => {
                if let Some(text) = self.talks.last_answer(&self.connection, id) {
                    self.copy_and_say(view, &text);
                }
            }
            TalkDo::Compact => self.talks.act(&self.connection, id, crate::app::talk::Act::Compact),
            TalkDo::Clear => self.talks.act(&self.connection, id, crate::app::talk::Act::Clear),
            TalkDo::Panel(of) => self.open_panel(view, id, of),
            TalkDo::Plans => self.open_plans(view, id),
            TalkDo::Size(by) => drop(crate::app::talk::zoom(by)),
            TalkDo::Export { page } => self.export_chat(view, id, page),
        }
        view.request_frame();
    }
}

/// The key a file gives one of its own jobs, as a menu shows it: ⌃G for Go
/// to Line. None where this computer has none for it.
fn file_key(does: &str) -> String {
    let rows = crate::app::place_keys::place("file").map_or(&[][..], |place| place.rows);
    rows.iter().filter(|row| row.does == does).find_map(|row| row.keys().first().map(crate::app::shortcuts::Chord::label)).unwrap_or_default()
}

//! What a person does in a chat's composer: writes, sends now or after,
//! stops, changes, reorders and sends at once what waits, brings back what
//! was said with ↑, names a file with "@" or a command with "/", quotes,
//! puts long pastes and files along, and keeps and parks the draft.

use super::asking::CLICK;
use super::chips::{self, Fill, Parked};
use super::mentions::{self, Names};
use super::panel::{self, Panel};
use super::placed;
use super::composer::{Composer, Does, Dock, Drag, Editing, File, Kept, Naming, Press, Shown};
use super::sending;
use super::slash::{self, Facts, Run};
use super::view::{Frame, Talk, Want};
use crate::app::{card::Paint, sidebar::Rect, theme::Theme};
use crate::chat::js::J;
use crate::review::files::Call;
use desktop::window::{Dropped, Key, Mouse, MouseKind, View, modifiers};
use std::time::{Duration, Instant};

/// What the feed keeps of the height when much stands at the foot, and the
/// least a card is then, in points.
const FEED_LEAST: f64 = 120.;
/// How high the feed of an untouched chat is at least for a line at its top
/// and the field in its middle.
const FRESH_LEAST: f64 = 160.;
/// What the feed keeps while an approval's command needs the room.
const FEED_LEAST_ASKED: f64 = 60.;
const CARD_LEAST: f64 = 116.;
/// A draft is told to the chat's program once nothing was typed for so
/// long.
pub const SAY_DRAFT: Duration = Duration::from_millis(700);
/// What ↑ brings back of a project: so many of its messages.
const SAID_MOST: usize = 100;
/// How many of the last items are looked through for the files they name.
const LOOKED_THROUGH: usize = 400;
/// Between a panel and what stands under it, in points.
const PANEL_GAP: f64 = 8.;
/// How long Return before the files are read is a name taken early.
const TAKEN_EARLY: Duration = Duration::from_secs(1);
/// What Reply quotes of a message: so many of its first lines.
const REPLY_LINES: usize = 4;
/// Said of a waiting message that is not there any more to be changed.
const GONE: &str = "It went to the agent before it could be edited.";
/// How long after a press under a message another press there is of the same
/// double click.
const AGAIN: Duration = Duration::from_secs(1);

/// The key that sends the first waiting message now, as tips name it.
pub const FIRST_NOW: &str = if cfg!(target_os = "linux") { "Ctrl+Return with the field empty" } else { "⌘↩ with the field empty" };

/// Codes of the keys the composer reads itself.
const RETURN: u16 = 0x24;
const ENTER: u16 = 0x4c;
const ESCAPE: u16 = 0x35;
const TAB: u16 = 0x30;
const RIGHT: u16 = 0x7c;
const UP: u16 = 0x7e;
const DOWN: u16 = 0x7d;

/// The kind it is kept as, what was said in a project.
pub const SAID: &str = "said";

/// Where what was said in the project at `root` is kept for ↑, on this
/// computer.
fn said_path(computer: &str, root: &str) -> Option<std::path::PathBuf> {
    crate::app::kept::path(SAID, &[computer, root])
}

/// What was said in a project, the newest last.
pub fn project_said(computer: &str, root: &str) -> Vec<String> {
    said_path(computer, root).map_or(Ok(Vec::new()), |path| said_at(&path)).unwrap_or_default()
}

/// What was said, as kept at `path`: none where nothing is kept, an error
/// where a file is there that cannot be read, or is no list of words.
fn said_at(path: &std::path::Path) -> Result<Vec<String>, String> {
    let Some(bytes) = crate::app::kept::read(path)? else { return Ok(Vec::new()) };
    match String::from_utf8(bytes).ok().and_then(|text| J::parse(&text)) {
        Some(J::Arr(list)) => Ok(list.iter().filter_map(|s| s.as_str().map(str::to_owned)).collect()),
        _ => Err("it is not a list this Moonship reads".into()),
    }
}

/// Keeps a message among what was said in its project: the oldest go
/// where there are too many, or where the list would be more than can be
/// read back. A list that could not be read is left as it is.
pub fn remember_said(computer: &str, root: &str, text: &str) {
    if text.trim().is_empty() || text.len() > 64 << 10 {
        return;
    }
    let Some(path) = said_path(computer, root) else { return };
    let Ok(mut said) = said_at(&path) else { return };
    said.retain(|s| s != text);
    said.push(text.to_owned());
    let over = said.len().saturating_sub(SAID_MOST);
    said.drain(..over);
    // Each as it is written, with the comma or bracket after it.
    let sizes: Vec<usize> = said.iter().map(|s| J::Str(s.clone()).text().len() + 1).collect();
    let mut total = sizes.iter().sum::<usize>() + 1;
    let mut first = 0;
    while total > crate::app::kept::MOST as usize && first + 1 < sizes.len() {
        total -= sizes.get(first).copied().unwrap_or(0);
        first += 1;
    }
    said.drain(..first);
    let _ = crate::app::kept::put(&path, J::Arr(said.into_iter().map(J::Str).collect()).text().as_bytes());
}

/// The words over a new chat's field, "Claude Code in moonship", over the
/// highest of what stands over it, `top`.
fn head(p: &mut Paint<'_, '_>, t: &Theme, frame: &Frame, heading: Option<(Rect, String, String, i32, i32)>, top: i32) {
    let Some((line, lead, name, a, b)) = heading else { return };
    let line = Rect { y: line.y.min(top - frame.px(36.)), ..line };
    let c = &t.chrome;
    p.text(line, &lead, crate::app::glyphs::Style::Body, crate::app::renderer::Align::Start, c.secondary);
    p.text(Rect { x: line.x + a, width: b + frame.px(4.), ..line }, &name, crate::app::glyphs::Style::Strong, crate::app::renderer::Align::Start, c.label);
}

impl Talk {
    /// How high the dock is for a column `width` points wide, `room`
    /// points high. The field grows with a long message to half of that, and
    /// the feed keeps at least 120 points. An approval's
    /// command then gets its room before the feed and the line over the
    /// field: the feed down to 60, the line away, and only then does the
    /// command scroll in its box, and all of the card where the chat is too
    /// low even for that. A question is cut instead, its inside scrolling,
    /// once the line gave way to it.
    pub fn dock_height(&self, width: f64, scale: f64, room: f64) -> f64 {
        self.card_width.set(width);
        self.code_room.set(None);
        self.card_cap.set(None);
        let card = self.card_natural(width, scale);
        // Whether the line stands is decided anew below, from the room.
        self.line_dropped.set(false);
        // A long text has all but the conversation's last lines; not under a
        // card that asks, or a panel.
        let full = self.composer.full && !self.fieldless() && self.own_field().is_none() && self.panel.is_none() && self.approval().is_none() && !self.question_shown();
        self.composer.fills.set(full);
        let feed = if full { FEED_LEAST_ASKED } else { FEED_LEAST };
        let over = if full { self.notices_height(width, scale) + card + if self.line_shown() { super::panels::line::ROOM } else { 0. } } else { 0. };
        self.composer.grows_in(width, room - over, feed);
        let field = if self.fieldless() { 0. } else { self.composer.card_height_with(width, scale, self.own_field()) };
        let notices = self.notices_height(width, scale);
        let total = |cut: f64| field + notices + self.cards_height(width, scale) - cut;
        // The line of what goes on, right over the field (0.30), and over
        // that the list of it that is open.
        let line = if self.line_shown() { super::panels::line::ROOM } else { 0. };
        self.reading.list_high.set(0.);
        let line = line + if line > 0. { self.lists_high((room - FEED_LEAST - field - notices - line).max(0.), room) } else { 0. };
        // A panel over the field takes what it needs of what the feed can
        // spare, after the field itself.
        let panel = self.panel.as_ref().filter(|_| !self.question_shown()).map_or(0., |o| {
            let spare = (room - FEED_LEAST - field - notices - line).max(0.);
            o.panel.height(width, (spare - PANEL_GAP).max(0.)).min(spare).max(0.) + PANEL_GAP
        });
        let total = |cut: f64| total(cut) + panel + line;
        let mut most = (room - feed).max(0.);
        let mut height = total(0.);
        if let Some(approval) = self.approval() {
            if height > most {
                most = (room - FEED_LEAST_ASKED).max(0.);
            }
            let full = approval.shown(None);
            if height > most && full > super::asking::CODE_LEAST {
                let over = ((height - most) / super::asking::code_row()).ceil() as usize;
                self.code_room.set(Some(full.saturating_sub(over)));
                height = total(0.);
            }
            // Still too high: the line gives way, as the strip does, so
            // that the feed keeps its least.
            if height > most && line > 0. {
                self.line_dropped.set(true);
                height -= line;
            }
            // What it asks about never stands out of sight over the chat.
            let card = self.cards_height(width, scale) - 8.;
            if height > room && card > CARD_LEAST {
                let cut = (height - room).min(card - CARD_LEAST);
                self.card_cap.set(Some(card - cut));
                height -= cut;
            }
            return height;
        }
        if height > most && card > CARD_LEAST {
            let given = if self.question_shown() && line > 0. { line } else { 0. };
            self.line_dropped.set(given > 0.);
            let cut = (height - given - most).min(card - CARD_LEAST).max(0.);
            self.card_cap.set((cut > 0.).then_some(card - cut));
            height = total(cut) - given;
        }
        height
    }

    /// The messages that wait, oldest first: their ids and words, one the
    /// person did not write said to be of who sent it ("Pull requests: …",
    /// "Scheduled task “Nightly”: …").
    pub fn queued(&self) -> Vec<(String, String)> {
        self.conv
            .state
            .arr("queue")
            .iter()
            .filter_map(|id| id.as_str())
            .filter_map(|id| self.conv.get(id))
            .map(|item| match crate::chat::sender(&item.j) {
                Some(who) => (item.id.clone(), format!("{who}: {}", item.str("text"))),
                None => (item.id.clone(), item.str("text").to_owned()),
            })
            .collect()
    }

    /// What each waiting message has besides words: its files, and how
    /// many of them are pictures.
    pub(super) fn queued_files(&self) -> Vec<(usize, usize)> {
        let of = |id: &J| {
            let files = id.as_str().and_then(|id| self.conv.get(id)).map(|item| item.j.arr("files").to_vec()).unwrap_or_default();
            (files.len(), files.iter().filter(|f| f.str("type").is_some_and(|t| t.starts_with("image/"))).count())
        };
        self.conv.state.arr("queue").iter().map(of).collect()
    }

    pub(super) fn working(&self) -> bool {
        self.conv.at_work()
    }

    /// Whether the model cannot be chosen here: told so, or not told at
    /// all by one followed in its Terminal.
    pub(super) fn model_locked(&self) -> bool {
        self.chosen_state().arr("options").iter().find(|o| o.str("id") == Some("model")).is_none_or(super::access::shut)
    }

    /// Why option `id` cannot be chosen now, where its agent's program says
    /// it: for the tip of its chip.
    pub(super) fn not_now(&self, id: &str) -> Option<String> {
        self.chosen_state().arr("options").iter().find(|o| o.str("id") == Some(id))?.str("why").map(str::to_owned)
    }

    /// What the model's chip says under the pointer, where it cannot be
    /// chosen here (0.30).
    pub(super) fn model_tip(&self) -> Option<String> {
        if !self.model_locked() {
            return None;
        }
        if let Some(why) = self.not_now("model") {
            return Some(why);
        }
        if let Some(asleep) = self.sleeps() {
            return Some(asleep.to_owned());
        }
        if self.helper() {
            return Some("A Helper keeps the model it was opened with".to_owned());
        }
        let name = self.conv.agent_name();
        Some(if self.conv.state.flag("follows") { format!("{name} in a Terminal: change the model there (Show Terminal)") } else { format!("{name} chooses its model itself") })
    }

    pub(super) fn can(&self, what: &str) -> bool {
        self.conv.state.arr("can").iter().any(|c| c.as_str() == Some(what))
    }

    /// What the chat tells of itself, for its commands.
    pub fn facts(&self) -> Facts<'_> {
        Facts { agent: self.conv.hello.str("agent").unwrap_or_default(), state: &self.conv.state }
    }

    /// Whether Return adds what is written to the turn that runs now: as
    /// the settings say, where the agent reads a message meanwhile.
    pub(super) fn return_adds(&self) -> bool {
        !self.composer.return_waits && self.can("steer")
    }

    /// The menu for what is written now.
    pub(super) fn follow_menu(&mut self) {
        self.knows_names();
        let files = self.files.clone();
        let names = files.as_deref().map(|c| c.paths.as_slice()).ok_or(if self.files_failed > 0 { Names::Failed } else { Names::Coming });
        let of_files = matches!(self.composer.token(), Some((Naming::File, ..)));
        self.files_awaited = (of_files && names == Err(Names::Coming)).then(|| self.files_awaited.unwrap_or_else(Instant::now));
        let lately = if of_files { self.lately() } else { Vec::new() };
        let facts = Facts { agent: self.conv.hello.str("agent").unwrap_or_default(), state: &self.conv.state };
        self.composer.follow(names, &lately, &facts);
    }

    /// A press in the field that takes the caret out of what is being named
    /// shuts its menu, as an arrow does; one within it leaves it open.
    fn pressed_elsewhere(&mut self) {
        if self.composer.menu.is_some() {
            self.follow_menu();
        }
    }

    /// The files a person is likely to name, the likeliest first: those
    /// opened lately in this window, and those this conversation is about,
    /// as a message named them or the agent read or edited them.
    fn lately(&self) -> Vec<String> {
        let mut lately = mentions::opened_from(self.route.name(), self.conv.folder());
        for item in self.conv.items.iter().rev().take(LOOKED_THROUGH) {
            match item.kind.as_str() {
                "user" => lately.extend(mentions::named_in(item.str("text")).rev().map(str::to_owned)),
                "step" if matches!(item.str("verb"), "read" | "edit") => lately.push(item.str("what").to_owned()),
                _ => {}
            }
            if lately.len() >= mentions::LATELY {
                break;
            }
        }
        lately
    }

    /// Takes the menu's lit row: its name is written, `on` where it is to be
    /// written on, a folder's by what is in it and a command's without being
    /// sent, or what it does is done; not twice by a key held down.
    fn take_row(&mut self, on: bool, again: bool) {
        let does = self.composer.accept(on).map(|row| row.does);
        match does {
            Some(Does::Send) if !again && !on => {
                self.send(!self.return_adds() && self.working());
            }
            Some(Does::Say) => {
                if let Some((file, ..)) = &self.composer.saying {
                    let request = J::obj().with("do", "commands").with("path", file.as_str());
                    self.ask(request);
                }
            }
            Some(Does::Run(name)) if !again => {
                self.after_edit();
                self.does_within(name);
            }
            _ => self.follow_menu(),
        }
        self.composer.keep();
    }

    /// Opens the file that says what the lit row does; whether there is one.
    fn opens_said(&mut self) -> bool {
        let Some(file) = self.composer.said_in().map(str::to_owned) else { return false };
        self.press_file(&file, 1);
        true
    }

    /// What was asked for the menu has come: the one that stands has it from
    /// here on. One that Esc closed meanwhile stays closed.
    pub(super) fn fill_menu(&mut self) {
        if self.composer.menu.is_some() || self.composer.searches() {
            self.follow_menu();
        } else {
            self.knows_names();
        }
    }

    /// Whether Stop stands at the field's end and Esc stops, words written
    /// or none: the agent works, and no card asks with keys of its own (an
    /// approval's Esc is Don't Allow; a question's folds it, and opens one
    /// that is folded, over a field with its Stop). A repository on its way
    /// has its own, in its line.
    pub(super) fn stops(&self) -> bool {
        let approval = self.open_ask().is_some_and(|a| a.str("of") == "allow" && !super::asking::takes_no_words(a));
        self.working() && !approval && !self.question_shown() && self.conv.state.get("clone").is_none()
    }

    /// Whether no field stands here: the agent starts in the Terminal itself
    /// once its folder is there, and only what waits for that is changed
    /// before (0.50).
    pub fn fieldless(&self) -> bool {
        self.conv.state.str("then") == Some("terminal") && self.composer.editing.is_none()
    }

    /// Whether nothing was said here yet, so that the field stands in the
    /// middle: what was made for the chat is said over it, at the top, where
    /// the feed is high enough for both.
    fn fresh(&self, high: f64) -> bool {
        let items = &self.conv.items;
        self.conv.ready && self.conv.state.get("clone").is_none() && items.iter().all(super::arriving::begins) && (items.is_empty() || high >= FRESH_LEAST)
    }

    /// Draws what stands at the foot: the composer, the line over it, the
    /// notices, a panel and what the agent asks. Where the caret is, for
    /// the input method.
    pub fn paint_writing(&mut self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme) -> Option<Rect> {
        if self.inner {
            return None;
        }
        let fresh = self.fresh(f64::from(frame.feed.height) / frame.scale);
        let empty = self.composer.empty();
        let approval = self.open_ask().is_some_and(|a| a.str("of") == "allow" && !super::asking::takes_no_words(a));
        // One's own answer to the question over the field, in the field,
        // while nothing of the field's own stands there.
        let own = self.own_field().is_some();
        // What the field takes, without what this agent lacks (0.30).
        let asks = match () {
            () if self.helper() => "Ask a follow-up…",
            () if self.can("shell") => "Ask anything · @ files · / commands · ! run a line",
            () => "Ask anything · @ files · / commands",
        };
        let goes = self.goes_on().and_then(|goes| if let super::return_key::GoesOn::Turn { name, .. } = goes { Some(format!("{name}  {}", self.send_sign())) } else { None });
        let proposed = goes.or_else(|| self.proposed().map(|words| format!("{}  ⇥", words.split_whitespace().collect::<Vec<_>>().join(" "))));
        let hint = self.own_hint();
        let placeholder = if own {
            &*hint
        } else if approval && self.refusable() && !self.a_message() {
            "Or tell it what to do instead"
        } else if self.composer.editing.is_some() {
            "Edit what waits"
        } else {
            proposed.as_deref().unwrap_or(asks)
        };
        let state = self.chosen_state().into_owned();
        // Pictures about to be sent are themselves, 44 points square.
        let side = (super::composer::THUMB * frame.scale).round() as usize;
        let thumbs: Vec<Option<u64>> = self
            .composer
            .files
            .iter()
            .map(|f| if f.picture() && !f.there { self.pictures.want(&self.waker, &super::pictures::Source::File(f.path.to_string_lossy().into_owned()), side, side, 6. * frame.scale) } else { None })
            .collect();
        // While it works with words written, both ways by their names, the
        // one Return takes first: where the agent reads a message meanwhile,
        // for a message and not a line to run or one being changed.
        let adds = self.return_adds();
        let ways = (self.can("steer") && self.composer.editing.is_none() && !fresh && !self.folded() && !super::panels::runs(&self.composer, &self.conv.state)).then_some(if adds { ["Send Now", "Queue"] } else { ["Queue", "Send Now"] });
        // The field shows the caret where the keys write in it: one's own
        // answer takes them once it is written in, or is the row the arrows
        // are at; and a note that is written has them.
        // Nor has it them while a field over the conversation does, or the
        // conversation itself.
        let caret_here = !self.writes_note()
            && !self.types_on_card()
            && (!own || self.own_has_keys())
            && self.reading.renaming.is_none()
            && !self.messages.sought()
            && !self.walks();
        let stop = self.stops() && self.can("stop");
        // What is being said is sent by it too, but not where Stop stands: no
        // button takes another's place for that.
        let said = self.saying && !self.note_is_heard() && !stop;
        let shown = Shown {
            thumbs,
            fresh,
            can_send: !own && self.composer.once.is_none() && (said || !empty && !(approval && self.composer.files.is_empty() && self.composer.quotes.is_empty() && self.composer.text().trim().is_empty())),
            stop,
            // It turns until the agent has stopped; once it can be ended
            // instead, a press counts again.
            stops: (self.conv.phase() == "stopping" && !self.can("hard")).then_some(self.spin),
            ways,
            cold: self.cold(),
            field: self.own_field(),
            options: &state,
            full: self.full(),
            placeholder,
            who: self.held_by.as_ref().map(super::composer::HeldBy::who),
            level: self.level_shown(),
            over: self.line_room(),
        };
        let mut heading = None;
        if fresh {
            let folder = self.conv.folder();
            let name = std::path::Path::new(folder).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let lead = format!("{} in ", self.conv.agent_name());
            let (a, b) = (super::text::wide(crate::app::glyphs::Style::Body, &lead), super::text::wide(crate::app::glyphs::Style::Strong, &name));
            let px = |v: f64| frame.px(v);
            let card_h = px(self.composer.card_height(f64::from(frame.column.width) / frame.scale, frame.scale));
            let foot = frame.dock.y + frame.dock.height - px(18.);
            let card_y = foot - (foot - frame.column.y) / 2 - card_h / 2 + px(20.);
            let x = frame.column.x + (frame.column.width - px(a + b)) / 2;
            let line = Rect { x, y: card_y - px(36.), width: px(a) + 2, height: px(22.) };
            heading = Some((line, lead, name, px(a), px(b)));
        }
        let foot = frame.dock.y + frame.dock.height - frame.px(18.);
        let (dock, hits, caret) = if self.fieldless() {
            heading = None;
            (Dock { card: Rect { y: foot, height: 0, ..frame.column }, ..Dock::default() }, Vec::new(), None)
        } else {
            self.composer.paint(p, t, frame.column, foot, &shown, self.dock_hover.as_ref(), self.focused && caret_here, if self.composer.parked == usize::MAX { 0 } else { self.composer.parked })
        };
        self.dock = dock;
        self.ring_field(self.dock.card, p, t);
        self.dock_hits = hits;
        self.paint_to_resume(frame, p, t, foot);
        // Stop where Send was: a second press there right after is not meant
        // for it (`not_meant`).
        let has = |press: &Press| self.dock_hits.iter().any(|(hit, _)| hit == press);
        self.turned = (has(&Press::Stop) && !has(&Press::Send)).then(|| self.turned.unwrap_or_else(Instant::now));
        // The line of what goes on, right over the field; the notices over
        // it, a panel over them, and what the agent asks over all.
        let field = self.dock.card.y;
        let mut over = self.paint_line_over(frame, p, t, field).unwrap_or(field);
        // The menu of files or commands floats over the line, and over a
        // panel where one is open.
        let mut menu_over = over;
        let (top, picks) = self.paint_notices(p, t, frame.column, over);
        over = top;
        let question = self.question_shown();
        if question && let Some(open) = &mut self.panel {
            // Under a question's card it takes no press.
            (open.place, open.pressed) = (Rect::default(), false);
        }
        if let Some(open) = self.panel.as_mut().filter(|_| !question) {
            let width = f64::from(self.dock.card.width) / frame.scale;
            let room = (f64::from(over - frame.feed.y) / frame.scale - FEED_LEAST - PANEL_GAP).max(0.);
            let h = frame.px(open.panel.height(width, room).min(room).max(0.));
            let r = Rect { x: self.dock.card.x, y: over - frame.px(PANEL_GAP) - h, width: self.dock.card.width, height: h };
            let pointer = self.panel_pointer.filter(|&(x, y)| r.contains(x, y));
            open.panel.paint(p, t, r, pointer);
            open.place = r;
            over = r.y;
            menu_over = r.y;
        }
        self.cards_place = Some((frame.column, over));
        let (mut cards, top) = self.paint_cards(p, t, frame.column, over);
        cards.extend(picks);
        head(p, t, frame, heading, top.min(over));
        let (top, card) = (top.min(over), self.dock.card);
        self.foot = Some(Rect { y: top, height: card.y + card.height - top, ..card });
        if let Some((place, rows)) = self.composer.paint_menu(p, t, frame.column, menu_over, frame.area.y, self.dock_hover.as_ref()) {
            // What lies under the menu is not pressed through it.
            let apart = |r: &Rect| r.x >= place.x + place.width || place.x >= r.x + r.width || r.y >= place.y + place.height || place.y >= r.y + r.height;
            cards.retain(|(_, card)| apart(card));
            self.dock_hits.retain(|(_, r)| apart(r));
            self.going.hits.retain(|(_, r, _)| apart(r));
            self.dock_hits.splice(0..0, rows);
        }
        self.card_hits = cards;
        // The card on the screen now is the one followed.
        if self.open_ask().is_some()
            && let Some(a) = self.asking.as_mut()
            && !std::mem::replace(&mut a.drawn, true)
        {
            a.came = Some(Instant::now());
        }
        caret.filter(|_| caret_here)
    }

    /// What of a card is at a point, in pixels.
    pub fn card_at(&self, x: f64, y: f64) -> Option<super::asking::Pick> {
        self.card_hits.iter().find(|(_, r)| r.contains(x, y)).map(|(pick, _)| pick.clone())
    }

    /// What a part of the card does that has no words; or a folder of it that
    /// is shown without its middle, whole.
    pub fn card_tip(&self, x: f64, y: f64) -> Option<String> {
        if let Some(tip) = self.tip_of_wait(x, y) {
            return Some(tip);
        }
        match self.card_at(x, y) {
            Some(super::asking::Pick::Fold) if self.folded() => return Some("Open the question (Esc)".to_owned()),
            Some(super::asking::Pick::Fold) => return Some("Fold the question to a line (Esc)".to_owned()),
            Some(super::asking::Pick::Back) => return Some("The question before (←)".to_owned()),
            Some(super::asking::Pick::Step(n)) => return self.step_tip(n),
            Some(super::asking::Pick::Choice(id)) => return self.choice_tip(&id),
            Some(super::asking::Pick::Whose) if self.answers_helper() => return Some("Show its conversation".to_owned()),
            Some(super::asking::Pick::Whose) => return Some("Show its step".to_owned()),
            Some(super::asking::Pick::Link(to)) => return Some(to),
            pick => {
                if let Some(tip) = self.tip_on_card(pick.as_ref(), x, y) {
                    return Some(tip);
                }
            }
        }
        self.card_folders.iter().find(|(r, whole, shown)| whole != shown && r.contains(x, y)).map(|(_, whole, _)| whole.clone())
    }

    /// The composer in words: its field and what it holds, its controls,
    /// and what waits.
    pub fn describe_writing(&self, out: &mut String) {
        if self.inner {
            return;
        }
        use std::fmt::Write as _;
        let r = self.dock.field;
        let words = self.composer.text().replace('\n', "⏎");
        let how = |f: &File| f.failed.as_ref().map(|why| format!(" ({why})")).or_else(|| (!f.ready()).then(|| " (on its way)".to_owned())).unwrap_or_default();
        let files: Vec<String> = self.composer.files.iter().map(|f| format!("{}{}", f.shown(), how(f))).collect();
        if !self.fieldless() {
            let _ = writeln!(out, "talk-composer {} {} {} {} {} {words}{}", self.terminal, r.x, r.y, r.width, r.height, if files.is_empty() { String::new() } else { format!(" | files {}", files.join(", ")) });
        }
        // Its caret, where it has the keys and the conversation has not.
        if self.focused && !self.fieldless() && !self.walks() {
            let _ = writeln!(out, "talk-caret {} 0 0 0 0", self.terminal);
        }
        if self.own_field().is_none() && !self.fieldless() {
            super::pills::describe(&self.composer.editor, self.dock.field, out);
        }
        let over: Vec<usize> = self.composer.quotes_over().into_iter().map(|(n, _)| n).collect();
        for (n, quote) in self.composer.quotes.iter().enumerate() {
            let place = if over.contains(&n) { "" } else { ", in the words" };
            let _ = writeln!(out, "write-quote {} {n} 0 0 0 {} | {} lines{place}", self.terminal, quote.from, quote.lines());
        }
        if let Some(editing) = &self.composer.editing {
            let _ = writeln!(out, "write-editing {} {} 0 0 0 {}", self.terminal, editing.place, editing.id.as_deref().unwrap_or("back to its place"));
        }
        if super::panels::runs(&self.composer, &self.conv.state) {
            let _ = writeln!(out, "parity-bang {} 0 0 0 0", self.terminal);
        }
        // What can be pressed of the dock, then of what waits in the feed.
        for (press, r) in self.dock_hits.iter().chain(&self.slot.hits) {
            let name = match press {
                Press::Plus => "plus".to_owned(),
                Press::Larger => "larger".to_owned(),
                Press::Model => "model".to_owned(),
                Press::Mode => "mode".to_owned(),
                Press::Send => "send".to_owned(),
                Press::Other => "other".to_owned(),
                Press::Stop => "stop".to_owned(),
                Press::Queued(id) => format!("queued-{id}"),
                Press::Unqueue(id) => format!("unqueue-{id}"),
                Press::SendNow(id) => format!("send-now-{id}"),
                Press::Edit(id) => format!("edit-{id}"),
                Press::Whole(id) => format!("whole-{id}"),
                Press::SendAll => "send-all".to_owned(),
                Press::ClearAll => "clear-all".to_owned(),
                Press::MoreQueued => "more-queued".to_owned(),
                Press::Unfile(n) => format!("unfile-{n}"),
                Press::Filed(n) => format!("file-{n}"),
                Press::MarkUp(n) => format!("mark-up-{n}"),
                Press::Look(n) => format!("look-{n}"),
                Press::TryFile(n) => format!("try-file-{n}"),
                Press::TryFiles => "try-files".to_owned(),
                Press::DontSend => "dont-send".to_owned(),
                Press::Unquote(n) => format!("unquote-{n}"),
                Press::Quoted(n) => format!("quote-{n}"),
                Press::Menu(n) => format!("menu-{n}"),
                Press::Said => "menu-said".to_owned(),
                Press::Undo => "undo".to_owned(),
                Press::Go => "go".to_owned(),
                Press::Offer => "offer".to_owned(),
                Press::Unsent => "unsent".to_owned(),
                Press::Reach => "reach".to_owned(),
                Press::Approve => "approve".to_owned(),
                Press::End => "end".to_owned(),
                Press::NotAnew => "not-anew".to_owned(),
                Press::Room => "room".to_owned(),
                Press::Shorten => "shorten".to_owned(),
                Press::Access => "access".to_owned(),
                Press::Parked => "parked".to_owned(),
                Press::Resume(n) => format!("resume-{n}"),
                Press::AllToResume => "resume-all".to_owned(),
                Press::Sleep => "sleep".to_owned(),
                Press::Says => "says".to_owned(),
                Press::EndGoal => "end-goal".to_owned(),
                Press::BringBack => "bring-back".to_owned(),
                Press::Compare => "compare".to_owned(),
                Press::KeepOne => "keep-one".to_owned(),
                Press::BranchBack => "branch-back".to_owned(),
                Press::BranchStays => "branch-stays".to_owned(),
                Press::WaitOpen(id) => format!("wait-open-{id}"),
                Press::WaitDone(id) => format!("wait-done-{id}"),
                Press::Helper(id) => format!("helper-{id}"),
                Press::Aloud(bar) => format!("aloud-{}", bar.name()),
                Press::Carried(does) => does.named().to_owned(),
                Press::Field => continue,
            };
            let said = match press {
                // A waiting row's first line, as it reads.
                Press::Queued(id) => self.queued().into_iter().find(|(q, _)| q == id).and_then(|(_, words)| words.lines().map(str::trim).find(|l| !l.is_empty()).map(str::to_owned)).unwrap_or_default(),
                Press::Whole(id) if self.waiting_open(id) => "open".to_owned(),
                Press::Menu(n) => self.composer.menu.as_ref().and_then(|m| m.items.get(*n)).map_or(String::new(), super::menu::Row::describe),
                Press::Said => self.composer.menu.as_ref().and_then(super::menu::Menu::lit).map_or(String::new(), |row| format!("{} | {}", row.says(), row.file.as_deref().unwrap_or("-"))),
                Press::Model | Press::Mode => {
                    let id = if *press == Press::Model { "model" } else { "mode" };
                    let shown = |id: &str| self.chosen_state().arr("options").iter().find(|o| o.str("id") == Some(id)).and_then(|o| o.str("shown")).unwrap_or_default().to_owned();
                    let mut said = if *press == Press::Mode { super::access::named(&shown(id)) } else { shown(id) };
                    // The model chip's effort, and who holds the chat with
                    // what its plan has left, where the window knows it.
                    if *press == Press::Model && let Some(held) = &self.held_by {
                        let account = match held.who().account {
                            "" => String::new(),
                            account => format!(" · {account}"),
                        };
                        let left = held.left.map_or_else(|| "-".to_owned(), |(left, tone)| format!("{left}% {}", format!("{tone:?}").to_lowercase()));
                        let effort = self.level_shown().map_or_else(|| shown("effort"), |(level, _)| level.to_owned());
                        said = format!("{said} | {effort} | {}{account} | {left}", held.agent.title());
                    }
                    said
                }
                Press::Access => super::access::Access::of(&self.chosen_state()).map_or(String::new(), |a| format!("{} | plan {}", a.shown, a.plan.as_ref().map_or("none", |p| if p.1 { "on" } else { "off" }))),
                // What the worded buttons say, while the agent works.
                Press::Send => self.dock.ways[0].unwrap_or_default().to_owned(),
                Press::Other => self.dock.ways[1].unwrap_or_default().to_owned(),
                Press::Room => self.fullness().unwrap_or_default(),
                Press::Shorten => self.cold().map(|(holds, first)| format!("{} {holds}", if first { "keep" } else { "compact" })).unwrap_or_default(),
                Press::Plus if self.dock.folded => "folded".to_owned(),
                Press::Go => self.conv.held().unwrap_or_default().to_owned(),
                Press::Offer => self.offer().map(super::notices::offered).unwrap_or_default().to_owned(),
                Press::Reach => self.away.as_ref().and_then(|(_, button)| *button).unwrap_or_default().to_owned(),
                Press::Parked => self.composer.parked.to_string(),
                Press::Resume(n) => self.to_resume_says(*n),
                Press::End => self.unheard().map(|(_, button)| button).unwrap_or_default().to_owned(),
                Press::BringBack => self.put_away.as_ref().map(|(_, button)| *button).unwrap_or_default().to_owned(),
                _ => String::new(),
            };
            let _ = writeln!(out, "talk-dock {name} {} {} {} {} {said}", r.x, r.y, r.width, r.height);
        }
        if let Some(why) = &self.composer.warning {
            let _ = writeln!(out, "talk-warning {} 0 0 0 0 {why}", self.terminal);
        }
        if let Some((level, out_still)) = self.level_shown() {
            let _ = writeln!(out, "talk-level {} 0 0 0 0 {level}{}", self.terminal, if out_still { " | stands out" } else { "" });
        }
        self.describe_notices(out);
        if let Some(open) = &self.panel {
            let r = open.place;
            let _ = writeln!(out, "write-panel {} {} {} {} {}", open.of, r.x, r.y, r.width, r.height);
            open.panel.describe(r, out);
        }
        self.describe_going(out);
    }

    /// The tokens the conversation holds, and how many it may, where the
    /// agent tells both.
    fn full(&self) -> Option<(f64, f64)> {
        let context = self.conv.state.get("context")?;
        super::composer::measured(context)
    }

    /// How full it is, in words.
    pub fn fullness(&self) -> Option<String> {
        self.full().map(|(used, of)| super::composer::fullness(used, of))
    }

    /// What in the dock, or of what waits at the conversation's end, is at
    /// a point, in pixels.
    pub fn dock_at(&self, x: f64, y: f64) -> Option<Press> {
        self.dock_hits.iter().chain(&self.slot.hits).find(|(_, r)| r.contains(x, y)).map(|(press, _)| press.clone())
    }

    /// Takes an answer to something asked; whether to draw again.
    pub(super) fn answered(&mut self, request: &J, answer: &J) -> bool {
        let changed = self.heard_answer(request, answer);
        self.offered(answer);
        changed
    }

    fn heard_answer(&mut self, request: &J, answer: &J) -> bool {
        if let Some(changed) = super::takeback::answered(self, request, answer).or_else(|| super::kin::answered(self, request, answer)).or_else(|| super::other_agent::answered(self, request, answer)) {
            return changed;
        }
        if self.plan_saved(request, answer) {
            return true;
        }
        let error = answer.str("error").map(str::to_owned);
        let key = request.str("key").unwrap_or_default().to_owned();
        // An answer to the panel's request is the panel's.
        if let Some(open) = self.panel.as_mut().filter(|o| o.keys.contains(&key)) {
            open.keys.retain(|k| *k != key);
            return open.panel.heard(request, answer);
        }
        if self.plans(&key, error.as_deref()) {
            return true;
        }
        // What went and was taken is kept no longer.
        let given = match self.composer.answered(&key) {
            Some(sent) if sent.earlier => return self.heard_of(sent, error),
            sent => sent.map(|sent| sent.draft),
        };
        match request.str("do").unwrap_or_default() {
            "picture" => {
                let (more, new) = self.pictures.heard(request, answer);
                if let Some(more) = more {
                    self.ask(more);
                }
                if new {
                    self.look_came();
                }
                new
            }
            "media" => self.film_told(request, answer),
            "answer" => {
                match error {
                    // Of the words that went with it the field's own come
                    // back; the notes of a plan never left their lines.
                    Some(error) => self.refused(request, given.as_ref().and_then(|given| given.str("text")), error),
                    // Taken: nothing of it is needed any more.
                    None => {
                        self.gives_back(request.str("ask").unwrap_or_default());
                        self.answering.retain(|a| request.str("ask") != Some(a.ask.as_str()));
                        self.notes_went(request.str("words").unwrap_or_default());
                    }
                }
                true
            }
            "drop" => {
                self.taken_out(&key, error.is_none());
                // One that waited where the agent is and was taken back
                // goes into the field.
                if let (None, Some(back)) = (&error, request.get("back")) {
                    self.back_in_the_field(back);
                }
                // The one taken back to change had gone to the agent first:
                // it is not sent again from the field.
                if let Some(error) = error {
                    if self.composer.editing.as_ref().is_some_and(|e| e.id.is_none() && e.dropping.as_deref() == Some(key.as_str())) {
                        self.gone_before_the_change(GONE);
                    } else {
                        self.composer.warning = Some(error);
                    }
                }
                true
            }
            // That it is being changed was not taken: it had gone, or is
            // changed elsewhere.
            "change" => {
                if let Some(error) = error
                    && self.composer.editing.as_ref().is_some_and(|e| e.stays().is_some() && e.dropping.as_deref() == Some(key.as_str()))
                {
                    let waits = request.str("id").is_some_and(|id| self.queued().iter().any(|(queued, _)| queued == id));
                    self.gone_before_the_change(if waits { &error } else { GONE });
                }
                true
            }
            "end-server" => {
                self.reading.ending.retain(|(_, asked)| *asked != key);
                self.composer.warning = error.or(self.composer.warning.take());
                true
            }
            "waited" | "shorten" | "begins" => {
                self.composer.warning = error.or(self.composer.warning.take());
                true
            }
            "send" | "edit" | "go" | "option" | "stop" | "act" | "form" | "compact" | "clear" | "move" | "now" | "go-on" | "set-up" => {
                if let Some(error) = error {
                    self.level_refused(&key);
                    let what = if given.is_some() { "Your message was not sent: " } else { "" };
                    let on_the_card = format!("{what}{error}");
                    if given.is_some() {
                        self.wants.push(Want::Stays { computer: self.route.name().to_owned(), terminal: self.terminal, why: error.clone() });
                    }
                    self.did_not_go(error, &on_the_card, given.as_ref());
                } else {
                    // A new conversation has another name in a Terminal.
                    self.answered_there(answer);
                    if request.str("do") == Some("stop") {
                        self.given_back(answer);
                    }
                }
                true
            }
            // A draft the program would not keep stands here alone.
            "draft" => match error {
                Some(why) => {
                    self.composer.draft_refused(&why);
                    true
                }
                None => {
                    self.composer.refused = None;
                    false
                }
            },
            // A line run with ! that did not run comes back (0.29, parity).
            "shell" => super::panels::shell_refused(self, given, error),
            "paths" => {
                self.paths_told(answer);
                true
            }
            "pull" => self.pull_told(request, answer),
            "page-tool" => {
                self.page_call_told(&key, answer);
                true
            }
            "visual" => {
                self.page_told(request, answer);
                true
            }
            "find" => {
                if request.str("of").is_some() {
                    self.messages_told(answer);
                } else {
                    self.find_told(request, answer);
                }
                true
            }
            "commands" if request.str("path").is_some() => {
                match (answer.str("text"), error) {
                    (Some(text), None) => {
                        if self.composer.says_skill(request.str("path").unwrap_or_default(), text) {
                            self.after_edit();
                        }
                    }
                    // A program of before lists its commands instead.
                    (_, error) => {
                        self.composer.saying = None;
                        self.composer.warning = Some(error.unwrap_or_else(|| "Moonship there cannot read a skill yet: its “/” name works.".into()));
                    }
                }
                true
            }
            "commands" => {
                let list = answer.arr("commands").iter().filter_map(slash::Told::of).collect();
                self.composer.commands = Some(list);
                self.fill_menu();
                true
            }
            "file" => {
                let key = answer.str("re").unwrap_or_default();
                let Some(at) = self.composer.files.iter().position(|f| f.asking.as_deref() == Some(key)) else { return false };
                self.composer.files[at].asking = None;
                match (answer.str("file"), error) {
                    (Some(id), None) => {
                        self.composer.files[at].id = Some(id.to_owned());
                        self.next_part(at);
                    }
                    (_, error) => self.composer.files[at].failed = Some(error.unwrap_or_else(|| "Not taken".into())),
                }
                true
            }
            "part" => {
                let key = answer.str("re").unwrap_or_default();
                let Some(at) = self.composer.files.iter().position(|f| f.asking.as_deref() == Some(key)) else { return false };
                self.composer.files[at].asking = None;
                match (answer.num("got"), error) {
                    (Some(got), None) => {
                        self.composer.files[at].sent = got as u64;
                        self.next_part(at);
                    }
                    (_, error) => self.composer.files[at].failed = Some(error.unwrap_or_else(|| "Not taken".into())),
                }
                true
            }
            _ => false,
        }
    }

    /// Sends the next part of a file, if it has more.
    fn next_part(&mut self, at: usize) {
        let Some(file) = self.composer.files.get(at) else { return };
        let (Some(id), true) = (file.id.clone(), file.sent < file.bytes) else { return };
        match file.part() {
            Some(data) => {
                let key = self.ask(J::obj().with("do", "part").with("file", id).with("data", data));
                if let Some(file) = self.composer.files.get_mut(at) {
                    file.asking = Some(key);
                }
            }
            None => {
                if let Some(file) = self.composer.files.get_mut(at) {
                    file.failed = Some("Could not be read".into());
                }
            }
        }
    }

    /// Puts files with the next message, and sends them on their way. Where
    /// words stand already each has its place among them, at the caret.
    pub fn attach(&mut self, paths: &[String]) {
        self.attach_all(paths, true);
        self.composer.recall = None;
        self.follow_menu();
        self.composer.keep();
        self.say_draft(false);
    }

    fn attach_all(&mut self, paths: &[String], placed: bool) {
        let helper = self.helper();
        for path in paths {
            match File::of(path) {
                Some(file) if !helper => {
                    if let Some(n) = crate::app::attached::again(&self.composer.files, &file) {
                        self.file_again(n, placed);
                    } else if !self.by_its_path(&file) && self.attach_file(file) && placed {
                        self.composer.place_file();
                    }
                }
                file => self.attach_no_file(path, file.is_some()),
            }
        }
    }

    /// What is dropped here: files go along, words are written.
    pub fn take_dropped(&mut self, items: &[Dropped]) {
        let paths: Vec<String> = items.iter().filter_map(|i| if let Dropped::File(p) = i { Some(p.clone()) } else { None }).collect();
        // An answer in one's own words takes no files, as a paste of them
        // does not: attaching would put its words out of sight while the
        // keys still write in them.
        if !self.writing_own() {
            self.attach(&paths);
        }
        for item in items {
            if let Dropped::Text(text) = item {
                self.insert(text);
            }
        }
    }

    /// What does not go with a message as a file: a folder, and for a
    /// Helper, which takes words alone, a file that can be read too. Its
    /// path is written, as in a new workspace's words, where the agent is on
    /// this computer; else the field says that it does not go, and why.
    fn attach_no_file(&mut self, path: &str, file: bool) {
        let at = std::path::Path::new(path);
        let name = at.file_name().unwrap_or(at.as_os_str()).to_string_lossy();
        if !file && !at.is_dir() {
            self.composer.warning = Some(format!("{name} could not be read, and does not go with the message."));
        } else if self.route.remote() && self.helper() {
            self.composer.warning = Some(format!("{name} is on this computer, where the Helper cannot read it."));
        } else if self.route.remote() {
            self.composer.warning = Some(format!("{name} is a folder of this computer: only files go with a message."));
        } else if file {
            self.insert(&if path.contains(char::is_whitespace) { format!("\"{path}\" ") } else { format!("{path} ") });
        } else {
            self.name_folder(path);
        }
    }

    /// Puts a file last of those that go with the message; whether it can go.
    pub(super) fn attach_file(&mut self, mut file: File) -> bool {
        if let Err(why) = crate::app::attached::admit(&self.composer.files, &file) {
            self.composer.warning = Some(why);
            return false;
        }
        let waits = file.begins_jpeg(Some(&self.waker));
        self.composer.files.push(file);
        if !waits {
            self.say_file(self.composer.files.len() - 1);
        }
        true
    }

    /// Tells the chat's program that file `at` of the field comes.
    pub(super) fn say_file(&mut self, at: usize) {
        let Some(file) = self.composer.files.get(at) else { return };
        let key = self.ask(J::obj().with("do", "file").with("name", file.name.as_str()).with("type", file.kind.as_str()).with("bytes", file.bytes));
        if let Some(file) = self.composer.files.get_mut(at) {
            file.asking = Some(key);
        }
    }

    /// Sends a file on its way anew that Undo brought back before all of it
    /// was there: what was told of it meanwhile found nobody.
    fn say_unsent(&mut self) {
        if self.composer.unsent_again() {
            let unsaid = |file: &File| !file.there && file.id.is_none() && file.asking.is_none() && file.failed.is_none() && !file.jpeg_comes();
            let unsaid: Vec<usize> = (0..self.composer.files.len()).filter(|&at| unsaid(&self.composer.files[at])).collect();
            unsaid.into_iter().for_each(|at| self.say_file(at));
        }
    }

    /// Sends the pictures on their way of which a JPEG was made meanwhile;
    /// whether there was one.
    pub(super) fn jpegs_came(&mut self) -> bool {
        let came: Vec<_> = self.composer.files.iter_mut().enumerate().filter_map(|(at, file)| Some((at, file.takes_jpeg()?))).collect();
        for (at, made) in &came {
            if let Err(why) = made {
                self.composer.warning = Some(why.clone());
            }
            self.say_file(*at);
        }
        !came.is_empty()
    }

    /// The files of this computer a draft kept, sent on their way again as
    /// soon as the draft stands in the field, for they are of what is written
    /// or sent there from then on. One no longer there is named.
    pub fn restore_files(&mut self) {
        for kept in std::mem::take(&mut self.composer.restore) {
            let Some(path) = kept.str("local") else { continue };
            chips::come_back_to(std::path::Path::new(path));
            let Some(mut file) = File::of(path) else {
                let name = kept.str("name").or_else(|| path.rsplit('/').next()).unwrap_or(path);
                self.composer.say(format!("{name} could not be read, and does not go with the message."));
                continue;
            };
            if let Some(lines) = kept.num("pasted") {
                file.pasted = Some(lines.max(0.) as usize);
                file.name = kept.str("name").filter(|n| n.ends_with(".txt")).map_or_else(|| format!("{}.txt", chips::PASTED), str::to_owned);
            }
            file.mark = placed::told(&kept);
            self.attach_file(file);
        }
        self.composer.find_places();
    }

    /// A paste too long for the field goes as a file of its own.
    fn attach_pasted(&mut self, text: &str) -> bool {
        let Some(path) = chips::keep_pasted(text) else { return false };
        let Some(mut file) = File::of(&path.to_string_lossy()) else { return false };
        file.pasted = Some(text.lines().count().max(1));
        file.name = format!("{}.txt", chips::PASTED);
        file.kind = "text/plain".into();
        if self.attach_file(file) {
            self.composer.place_file();
        }
        true
    }

    /// The files of the message, as the chat's program takes them: an
    /// upload's id, or one there already by its path.
    fn file_refs(&self) -> Vec<J> {
        self.composer
            .files
            .iter()
            .filter_map(|f| if f.there { Some(J::obj().with("path", f.path.display().to_string()).with("name", f.name.as_str()).with("type", f.kind.as_str()).with("bytes", f.bytes)) } else { f.id.clone().map(J::from) })
            .collect()
    }

    /// Return in the field, and the button at its end: over an approval a
    /// message of its own waits its turn, and words begun under it are its
    /// no.
    pub(super) fn send_or_answer(&mut self) {
        if !self.behind_the_card() && !self.instead() {
            let adds = self.return_adds() || !self.working();
            self.send(!adds);
        }
    }

    /// Sends what is written: now, read at the agent's next step while it
    /// works, or after, in the queue. A command of Moonship's runs. Whether
    /// a message went.
    pub fn send(&mut self, after: bool) -> bool {
        // Under a question folded to a line it waits, and the field says so.
        let folded = self.folded();
        let went = self.send_written(after || folded);
        self.written_anew();
        if went {
            self.heard_of_hook();
        }
        if went && folded {
            self.composer.warning = Some(super::asking::WAITS.to_owned());
        }
        went
    }

    /// With the field empty, what is written from now on is written with the
    /// card in front of the person, typed or pasted.
    pub(super) fn written_anew(&mut self) {
        if self.composer.empty()
            && let Some(asking) = &mut self.asking
        {
            asking.before = false;
        }
    }

    fn send_written(&mut self, after: bool) -> bool {
        if self.composer.quotes.is_empty() && self.composer.files.is_empty() && self.composer.editing.is_none() {
            let text = self.composer.text().to_owned();
            // A line that begins with ! runs in the workspace (0.29, parity).
            match super::panels::bang(self, &text) {
                Some(true) => {
                    self.composer.clear();
                    self.composer.keep();
                    self.say_draft(true);
                    return false;
                }
                Some(false) => return false,
                None => {}
            }
            if let Some((slash, rest)) = self.ours(&text) {
                let rest = rest.to_owned();
                return self.run(slash, &rest, after);
            }
            if let Some(why) = super::panels::no_context(self, &text) {
                self.composer.warning = Some(why);
                return false;
            }
        }
        if self.composer.empty() {
            // Emptied while it was being changed: it stays out of the queue.
            if let Some(editing) = self.composer.editing.take() {
                if let Some(id) = editing.stays() {
                    self.ask(J::obj().with("do", "drop").with("id", id));
                }
                self.allow_again(false);
                self.composer.take(&editing.before);
                self.restore_files();
                self.composer.keep();
            }
            return false;
        }
        if !self.composer.files.iter().all(File::ready) {
            self.composer.goes_once_ready(after);
            return false;
        }
        if let Some(why) = self.not_anew() {
            self.composer.warning = Some(why);
            return false;
        }
        self.settle_level(true);
        if self.composer.editing.is_none() && self.asks_where(after) {
            return false;
        }
        let text = self.composer.message();
        // An agent's own command never goes into a turn that runs: it is a
        // turn of its own and waits for it, as both peers have it.
        let after = after || self.working() && self.agents_command(&text);
        let files = J::Arr(self.file_refs());
        let draft = self.composer.draft();
        let told = |request: J| self.composer.gives_keys(request);
        let key = match self.composer.editing.clone() {
            Some(Editing { id: Some(id), .. }) => {
                let request = self.with_its_choices(told(J::obj().with("do", "edit").with("id", id).with("text", text.as_str()).with("files", files)));
                self.ask(request)
            }
            Some(Editing { id: None, place, was, .. }) => {
                let mut request = told(J::obj().with("do", "send").with("text", text.as_str()).with("files", files).with("when", "after").with("place", place));
                if let Some(folder) = was.as_ref().and_then(|was| was.str("in")) {
                    request.set("in", folder);
                }
                if was.is_some_and(|was| was.flag("held")) && self.can("instead") {
                    request.set("hold", true);
                }
                self.ask(request)
            }
            None => {
                let request = told(J::obj().with("do", "send").with("text", text.as_str()).with("files", files).with("when", if after { "after" } else { "now" }));
                let request = self.sends_anew(request);
                self.ask_in_turn(request)
            }
        };
        self.keep_sent(key, draft);
        if let Some((computer, project)) = self.composer.project.clone() {
            remember_said(&computer, &project, self.composer.text());
        }
        let before = self.composer.editing.take().map(|e| e.before);
        self.composer.clear();
        if let Some(before) = before {
            self.composer.take(&before);
            self.restore_files();
        }
        self.composer.keep();
        self.say_draft(true);
        self.has_sent();
        self.went = Some(Instant::now());
        true
    }

    /// What was asked did not go, as `why` says over the field. A question's
    /// card hides the field: there the card says it, in the words of
    /// `on_the_card`, and how it is answered still (0.31). What was written
    /// for it is in the field again.
    pub(super) fn did_not_go(&mut self, why: String, on_the_card: &str, given: Option<&J>) {
        if self.question_shown()
            && let Some(a) = self.asking.as_mut()
        {
            let key = if cfg!(target_os = "linux") { "Shift+Return" } else { "⇧Return" };
            a.said = Some(format!("{}. A number, a press or {key} answers this question.", on_the_card.trim_end_matches('.')));
        }
        self.composer.warning = Some(why);
        if let Some(given) = given {
            self.back_in_the_field(given);
        }
    }

    /// Puts what did not go where it was written, with what stands there
    /// since after it; while a waiting message is changed in the field, with
    /// what that gives the field back to.
    pub(super) fn back_in_the_field(&mut self, given: &J) {
        if let Some(editing) = &mut self.composer.editing {
            editing.before = chips::together(given, &editing.before);
            self.composer.keep();
            return;
        }
        self.no_answer();
        let both = chips::together(given, &self.composer.draft());
        self.composer.take(&both);
        (self.composer.recall, self.composer.menu) = (None, None);
        self.restore_files();
        self.composer.keep();
    }

    /// What comes into the field by itself, or is brought there, is a message
    /// of its own, as on the phones: only words written or said for the card
    /// in front answer it.
    pub(super) fn no_answer(&mut self) {
        if let Some(asking) = &mut self.asking {
            asking.before = true;
        }
    }

    /// Whether the field holds a command and no words: one of Moonship's or
    /// a line for the shell, which run at once, or one of the agent's own,
    /// which waits for a turn of its own. Until the agent's own are known,
    /// whatever begins as one does.
    pub(super) fn a_command(&self) -> bool {
        let text = self.composer.text();
        super::panels::runs(&self.composer, &self.conv.state)
            || text.trim_start().starts_with('/') && (self.composer.commands.is_none() || self.ours(text).is_some() || self.agents_command(text))
    }

    /// Moonship's command that `text` runs here, with the words after it:
    /// none that gives way to the agent's own of that name.
    fn ours<'t>(&self, text: &'t str) -> Option<(&'static slash::Slash, &'t str)> {
        let facts = self.facts();
        slash::typed(text, &facts).filter(|(slash, _)| !(super::panels::gives_way(slash, &facts) && self.agents_command(text)))
    }

    /// Runs a command of Moonship's with the words after it, those that are
    /// a message sent as `after` says. Whether a message went.
    fn run(&mut self, slash: &slash::Slash, rest: &str, after: bool) -> bool {
        // The words after it wait for its answer, and none comes.
        if matches!(slash.run, Run::Plan) && !rest.is_empty() && self.lost.is_some() {
            let why = super::sent::not_sent(super::sent::LOST);
            self.did_not_go(why.clone(), &why, None);
            return false;
        }
        let draft = self.composer.draft();
        self.composer.clear();
        self.composer.keep();
        self.say_draft(true);
        match slash.run {
            Run::Program("clear") if self.can("anew") => self.begin_anew(rest),
            Run::Program(what) => {
                // Words after it go with it: what a compaction keeps.
                let mut request = J::obj().with("do", what);
                if !rest.is_empty() {
                    request.set("words", rest);
                }
                let key = self.ask(request);
                if !rest.is_empty() {
                    self.keep_sent(key, draft);
                }
            }
            Run::Plan if rest.is_empty() => self.does_within(slash.name),
            Run::Plan => {
                // With words after it, it plans them.
                let Some((plan, ..)) = self.planning_first() else { return false };
                let after = after || self.keeps_its_mode();
                return self.plan(&plan, rest, draft, after);
            }
            Run::Model => self.does_within(slash.name),
            Run::Window => self.wants.push(Want::Slash(self.terminal, slash.name.to_owned(), rest.to_owned())),
            Run::Chat(run) => run(self, rest),
        }
        false
    }

    /// The choice that is planning first, whether it is chosen, and the one
    /// it goes back to.
    fn planning_first(&self) -> Option<(String, bool, String)> {
        let state = &self.conv.state;
        // An older program has the choice, and no more of it.
        let older = || Some((slash::plan_choice(state)?.str("id")?.to_owned(), false, String::new()));
        super::access::Access::of(state).and_then(|access| access.plan).or_else(older)
    }

    /// Plans first or not, or chooses the model, and leaves what is written
    /// as it is.
    fn does_within(&mut self, name: &str) {
        match name {
            "/plan" => {
                if let Some((plan, on, back)) = self.planning_first() {
                    self.choose("mode", if on { &back } else { &plan });
                }
            }
            _ => self.wants.push(Want::Menu(self.terminal, "model".into(), self.dock.model)),
        }
    }

    /// Sends a message that did not go, or may not have, once more: its
    /// words and its files, as a new message.
    pub fn send_again(&mut self, id: &str) {
        let Some(item) = self.conv.get(id) else { return };
        let (text, edits) = (item.str("text").to_owned(), item.str("access") == "edits");
        let files = chips::by_path(&item.j);
        if text.trim().is_empty() && files.is_empty() {
            return;
        }
        // A second press before the first is answered sends it no second time.
        let on_its_way = self.asked.iter().any(|(_, r)| r.str("do") == Some("send") && r.str("text") == Some(text.as_str()));
        if on_its_way || self.pressed_twice(id) {
            return;
        }
        self.allow_again(edits);
        // A program before 0.29 takes no file by its path.
        let files = if self.can("move") { files } else { vec![] };
        let mut request = J::obj().with("do", "send").with("text", text).with("files", J::Arr(files)).with("when", "now");
        // It stands in the place of the one that did not go (0.48).
        if self.can("instead") {
            request.set("instead", id);
        }
        self.ask(request);
        self.has_sent();
    }

    /// Whether a press on what stands under message `id` is the second of a
    /// double click: on the same, or on one that moved under the pointer as
    /// the first went.
    pub(super) fn pressed_twice(&mut self, id: &str) -> bool {
        let again = |(last, at): &(String, Instant)| at.elapsed() < if last == id { AGAIN } else { CLICK };
        if self.pressed_below.as_ref().is_some_and(again) {
            return true;
        }
        self.pressed_below = Some((id.to_owned(), Instant::now()));
        false
    }

    /// The last message of the person's, where it was not sent and may be
    /// taken up again.
    fn last_unsent(&self) -> Option<String> {
        let last = self.conv.items.iter().rfind(|item| item.kind == "user" && crate::chat::sender(&item.j).is_none())?;
        (self.can("instead") && matches!(last.str("state"), "failed" | "unsure")).then(|| last.id.clone())
    }

    /// Stops the agent. What it has not processed comes back, as with Esc in
    /// its own program (0.55): into an empty field also the message it had
    /// only begun to think about.
    pub fn stop(&mut self) {
        let mut request = J::obj().with("do", "stop").with("hard", self.can("hard"));
        if self.can("recall") {
            let free = self.composer.empty() && self.composer.editing.is_none();
            request.set("take", if free { "all" } else { "unread" });
        }
        self.ask(request);
    }

    /// The last message that waits to be read where the agent is, which gives
    /// it back.
    fn last_unread(&self) -> Option<&super::model::Item> {
        self.conv.items.iter().rfind(|item| super::below::comes_back(&self.conv, item))
    }

    /// The last message that waits, in the queue or with the agent, is taken
    /// up into the empty field to be changed, as in an agent's own program
    /// (0.55). Whether there was one.
    fn takes_up_last(&mut self) -> bool {
        let queued = self.last_editable().and_then(|id| self.conv.get(&id)).map(|item| (item.at, item.id.clone()));
        let unread = self.last_unread().map(|item| (item.at, item.id.clone()));
        match (queued, unread) {
            (Some((_, id)), None) => self.edit_queued(&id),
            (Some((at, id)), Some((read, _))) if at >= read => self.edit_queued(&id),
            (_, Some((_, id))) => self.dont_send(&id),
            (None, None) => return false,
        }
        true
    }

    /// Whether message `id` is the one that comes up so.
    pub fn comes_up(&self, id: &str) -> bool {
        self.last_editable().as_deref() == Some(id)
    }

    /// What the person said in this chat, newest first, then in its
    /// project, as far as this computer remembers it.
    fn said(&self) -> Vec<String> {
        let mut said: Vec<String> = self.conv.items.iter().rev().filter(|i| i.kind == "user" && i.str("state") != "waiting" && crate::chat::sender(&i.j).is_none()).map(|i| i.str("text").to_owned()).filter(|t| !t.trim().is_empty()).collect();
        // The same said twice in a row comes back once.
        said.dedup();
        if let Some((computer, project)) = &self.composer.project {
            for text in project_said(computer, project).into_iter().rev() {
                if !said.contains(&text) {
                    said.push(text);
                }
            }
        }
        said
    }

    /// ↑ and ↓ in a field that is empty or holds what ↑ brought: what was
    /// said before, and back.
    fn recall(&mut self, older: bool) -> bool {
        let said = self.said();
        let text = self.composer.text().to_owned();
        let (at, draft) = match &self.composer.recall {
            Some((at, draft)) if said.get(*at).is_some_and(|s| *s == text) => (Some(*at), draft.clone()),
            _ if text.is_empty() && older => (None, String::new()),
            _ => return false,
        };
        let next = match (at, older) {
            (None, true) => 0,
            (Some(at), true) => (at + 1).min(said.len().saturating_sub(1)),
            (Some(0), false) => {
                self.composer.set(&draft);
                self.composer.recall = None;
                return true;
            }
            (Some(at), false) => at - 1,
            (None, false) => return false,
        };
        let Some(words) = said.get(next).cloned() else { return false };
        self.composer.set(&words);
        self.composer.recall = Some((next, draft));
        self.no_answer();
        true
    }

    /// A message that waits where the agent is, as for an agent stopped in
    /// its shell, is taken back: once the chat's program says that nothing
    /// of it was typed, its words go into the field. So do those of one that
    /// was not sent.
    pub(super) fn dont_send(&mut self, id: &str) {
        if self.composer.editing.is_some() {
            self.composer.warning = Some("Send or put back the one being edited first.".into());
            return;
        }
        if self.pressed_twice(id) || self.asked_about(id, &["drop"]) {
            return;
        }
        let Some(item) = self.conv.get(id) else { return };
        let (back, edits) = (J::obj().with("text", item.str("text")).with("files", J::Arr(chips::files_told(&item.j))), item.str("access") == "edits");
        self.ask(J::obj().with("do", "drop").with("id", id).with("back", placed::apart(&back)));
        self.allow_again(edits);
    }

    /// What the agent had not processed as it was stopped, if anything, before
    /// what stands in the field by now.
    fn given_back(&mut self, answer: &J) {
        let files = chips::files_told(answer);
        let text = answer.str("text").unwrap_or_default();
        if !text.trim().is_empty() || !files.is_empty() {
            self.back_in_the_field(&placed::apart(&J::obj().with("text", text).with("files", J::Arr(files))));
        }
    }

    /// What a Helper may do goes with each message: one taken up again has
    /// what was chosen for it, whatever was chosen since.
    pub(super) fn allow_again(&mut self, edits: bool) {
        if self.helper() {
            self.choose("mode", if edits { "edits" } else { "ask" });
        }
    }

    /// Whether waiting message `id` is the person's to change: what a
    /// Helper's opener sent it is its opener's.
    /// Nor is one that somebody changes elsewhere.
    pub(super) fn editable(&self, id: &str) -> bool {
        self.changed_by(id).is_none() && (!self.helper() || self.conv.get(id).is_some_and(|item| crate::chat::sender(&item.j).is_none()))
    }

    /// Who changes waiting message `id` in another window or on a phone.
    pub(super) fn changed_by(&self, id: &str) -> Option<&str> {
        self.conv.get(id).and_then(|item| item.j.get("changing")?.str("by")).filter(|_| self.composer.changes() != Some(id))
    }

    /// The last of those that wait that the person may change.
    pub fn last_editable(&self) -> Option<String> {
        self.queued().into_iter().map(|(id, _)| id).rfind(|id| self.editable(id))
    }

    /// Whether Option with an arrow is the field's, for what waits: the one
    /// being changed goes up or down the queue, and in an empty field ⌥↑
    /// takes the last up to be changed, as ↑ alone does, or the last said
    /// where that was not sent. Else it goes from one of the
    /// person's messages to the next, or moves the caret among words.
    pub fn moves_what_waits(&self, up: bool) -> bool {
        match &self.composer.editing {
            _ if self.question_shown() => false,
            Some(editing) => (editing.id.is_none() || editing.stays().is_some()) && !self.helper(),
            None => up && self.composer.menu.is_none() && self.composer.empty() && (self.last_editable().is_some() || self.last_unread().is_some() || self.last_unsent().is_some()),
        }
    }

    /// A waiting message goes back into the field to be changed: it stays
    /// where it waits, and nothing of the queue goes until it is changed
    /// (0.50); with an older program out of the queue, to go back to its
    /// place, or changed where it waits by one before 0.29. One a Helper has
    /// waiting goes last again, as its record takes them in the order they
    /// come.
    fn edit_queued(&mut self, id: &str) {
        if !self.editable(id) {
            return;
        }
        if self.composer.editing.is_some() {
            self.composer.warning = Some("Send or put back the one being edited first.".into());
            return;
        }
        // A level stepped to just now is still for the conversation.
        self.settle_level(true);
        let Some(item) = self.conv.get(id) else { return };
        let edits = item.str("access") == "edits";
        let mut message = J::obj().with("text", item.str("text")).with("files", J::Arr(chips::files_told(&item.j)));
        // Changed, it waits on for the folder it was written for.
        if let Some(folder) = item.j.str("for") {
            message.set("in", folder);
        }
        let before = self.composer.draft();
        if self.can("change") && !self.helper() {
            // It is only now put back.
            if self.asked_about(id, &["change"]) {
                return;
            }
            let place = self.queued().iter().position(|(q, _)| q == id).unwrap_or(0);
            self.composer.clear();
            self.composer.take(&placed::apart(&message));
            self.composer.editing = Some(Editing { id: Some(id.to_owned()), place, before, dropping: None, was: Some(message) });
            self.composer.goes_with = self.goes_with(id);
            self.change_on();
        } else if self.can("move") || self.helper() {
            let place = if self.helper() { usize::MAX } else { self.queued().iter().position(|(q, _)| q == id).unwrap_or(0) };
            let key = self.ask(J::obj().with("do", "drop").with("id", id));
            self.allow_again(edits);
            if edits {
                message.set("access", "edits");
            }
            // Where it was held, it is held again as it goes back (0.48).
            if self.conv.held().is_some() {
                message.set("held", true);
            }
            self.composer.clear();
            self.composer.take(&placed::apart(&message));
            self.composer.editing = Some(Editing { id: None, place, before, dropping: Some(key), was: Some(message) });
        } else {
            self.composer.clear();
            self.composer.set(item.str("text"));
            self.composer.editing = Some(Editing { id: Some(id.to_owned()), place: 0, before, dropping: None, was: None });
        }
        self.composer.keep();
    }

    /// Tells the chat's program that the waiting message in the field is
    /// being changed here: as that begins, and again over a new connection,
    /// for it ends with the one it was told over.
    pub(super) fn change_on(&mut self) {
        let Some(id) = self.composer.changes().map(str::to_owned) else { return };
        if self.asked_about(&id, &["change", "drop"]) {
            return;
        }
        let key = self.ask(J::obj().with("do", "change").with("id", id).with("by", super::line::signed()));
        if let Some(editing) = &mut self.composer.editing {
            editing.dropping = Some(key);
        }
    }

    /// Esc while a waiting message is changed: it goes back as it was, and
    /// what stood in the field before is there again.
    pub(super) fn put_back(&mut self) {
        let Some(editing) = self.composer.editing.take() else { return };
        if let Some(id) = editing.stays() {
            self.ask(J::obj().with("do", "change").with("id", id).with("end", true));
        } else if let (None, Some(was)) = (&editing.id, &editing.was) {
            self.waits_again(was, editing.place, was.flag("held"));
        }
        self.no_level_of_its_own();
        self.composer.clear();
        self.composer.take(&editing.before);
        self.restore_files();
        self.composer.keep();
    }

    /// The waiting message in the field to be changed had gone to the agent
    /// by then, or cannot be changed for another reason, as `why` says: what
    /// stood in the field before is there again. What was changed until the
    /// answer came stays, before that.
    fn gone_before_the_change(&mut self, why: &str) {
        let Some(Editing { before, was, .. }) = self.composer.editing.take() else { return };
        self.no_level_of_its_own();
        self.allow_again(false);
        let as_it_was = was.is_none_or(|was| {
            let files = was.arr("files").iter().filter_map(File::there_of).count();
            self.composer.message() == was.str("text").unwrap_or_default() && self.composer.files.len() == files
        });
        if as_it_was {
            self.composer.take(&before);
        } else {
            self.composer.add(&before);
            self.no_answer();
        }
        self.restore_files();
        self.composer.keep();
        self.composer.warning = Some(if as_it_was { why.to_owned() } else { format!("{why} What you wrote is still here.") });
    }

    /// Whether `text` is one of the agent's own commands: a word it lists
    /// after "/".
    fn agents_command(&self, text: &str) -> bool {
        let word = text.split_whitespace().next().unwrap_or_default();
        word.starts_with('/') && self.composer.commands.as_ref().is_some_and(|list| list.iter().any(|told| told.name == word))
    }

    /// The first waiting message goes now: ⌘Return in an empty field. Both
    /// peers' ⇧⌘Return is Zoom Pane here (Ghostty's key), and ⌥⌘Return sends
    /// and leads on: it has no other key.
    fn send_first_now(&mut self) {
        let Some((id, _)) = self.queued().first().cloned() else { return };
        if self.can("move") {
            self.ask(J::obj().with("do", "now").with("id", id));
            self.has_sent();
        }
    }

    /// A key for the panel open over the field; whether it took it. Esc it
    /// leaves puts it away. While words are written, what lets a draft put
    /// aside go changes the field, as everywhere, and Return is the field's
    /// but where something of the panel was chosen after them.
    fn panel_key(&mut self, view: View, key: &Key) -> bool {
        let written = !self.composer.text().is_empty() || !self.composer.files.is_empty() || !self.composer.quotes.is_empty();
        let enter = matches!(key.code, RETURN | ENTER) && !key.composing;
        let Some(open) = self.panel.as_mut().filter(|open| !(written && (enter && !open.panel.has_return() || open.of == super::drafts::OF && super::drafts::lets_go(key)))) else { return false };
        let reply = open.panel.key(view, key);
        let away = key.code == ESCAPE && !key.composing;
        if !self.panel_did(reply) {
            if !away {
                return false;
            }
            self.panel = None;
        }
        self.typed = Some(Instant::now());
        true
    }

    /// A key for the composer, or the note that is written; whether it took
    /// it.
    pub fn key(&mut self, view: View, key: &Key, scale: f64) -> bool {
        if self.note_key(view, key, scale) || self.key_on_card(view, key) {
            return true;
        }
        // What an open panel takes answers no approval: Esc puts the panel
        // away, and Return is for its line or its row. ⌘Return allows all the
        // same, and a question stands in the panel's place.
        self.follow_ask();
        let allows = matches!(key.code, RETURN | ENTER) && !key.composing && sending::primary(key);
        if !allows && !self.question_shown() && self.panel_key(view, key) {
            return true;
        }
        if self.card_key(key, scale) {
            self.after_edit();
            return true;
        }
        if self.fieldless() && !(key.code == UP && key.modifiers & modifiers::OPTION != 0 && self.moves_what_waits(true)) {
            return false;
        }
        self.typed = Some(Instant::now());
        let field = self.field_place();
        if self.writing_own() {
            let taken = self.field().key(view, key, field, scale);
            self.own_written(taken);
            return true;
        }
        if allows && !self.question_shown() && self.panel_key(view, key) {
            return true;
        }
        if self.resume_key(key) {
            return true;
        }
        // The agent's keys for its modes, thinking, background and to-dos
        // (0.29, parity).
        if super::panels::key(self, key) {
            return true;
        }
        self.copies_by_key(key);
        let held = key.modifiers;
        let shift = held & modifiers::SHIFT != 0;
        let option = held & modifiers::OPTION != 0;
        let primary = sending::primary(key);
        let by_command = matches!(key.code, RETURN | ENTER) && sending::held_in(&self.composer.editor);
        if !key.composing {
            match key.code {
                // One that neither sends nor takes a row is a new line.
                // Before the files are read it is a name taken early, and
                // sends no half of one; where that takes long, it sends.
                RETURN | ENTER if !shift && !primary && self.composer.menu.is_some() && self.files_awaited.is_some_and(|since| since.elapsed() < TAKEN_EARLY || self.open_ask().is_some()) => return true,
                RETURN | ENTER if !shift && (sending::sends(key, by_command) || self.composer.row_lit()) => {
                    if !primary && self.composer.row_lit() {
                        self.take_row(false, key.repeat);
                    } else if primary && option {
                        if !key.repeat {
                            self.send_onward();
                        }
                    } else if primary && !by_command && !key.repeat && self.words_first(super::said::Asked::Other) {
                    } else if primary && !key.repeat && self.composer.empty() && self.working() && self.composer.editing.is_none() && !self.folded() {
                        // ⌘Return with nothing written: the first waiting
                        // message goes now. Not past a question that is
                        // folded: the agent would drop that unanswered.
                        self.send_first_now();
                    } else if !key.repeat && !self.return_goes_on() {
                        // Return as the settings say while it works; ⌘Return
                        // the other way, but where it is what sends.
                        let adds = self.return_adds() || !self.working();
                        self.send(if primary && !by_command { adds } else { !adds });
                    }
                    self.composer.keep();
                    return true;
                }
                // ⇧⌘Return is Zoom Pane's, in the Window menu, also while
                // the field has the keys: the field takes nothing of it.
                RETURN | ENTER if shift && primary => return false,
                ESCAPE => {
                    // One that closed something does not stop the agent, nor
                    // does the next right behind it, or it held down.
                    let closed = self.closed.replace(Instant::now());
                    if self.composer.shut_menu() || self.composer.once.take().is_some() {
                    } else if self.composer.drag.take().is_some() {
                        // The waiting message stays where it was.
                        self.dock_pressed = None;
                    } else if self.composer.fills.get() {
                        self.composer.full = false;
                    } else if self.composer.editing.is_some() {
                        self.put_back();
                    } else if let Some((_, draft)) = self.composer.recall.take() {
                        self.composer.set(&draft);
                    } else if self.side_shuts() || self.answers_no_more() {
                        // What is open beside the chat goes first, and the
                        // words one answers to before the agent stops.
                        self.closed = Some(Instant::now());
                    } else {
                        self.closed = None;
                        if self.stops() && !key.repeat && closed.is_none_or(|at| at.elapsed() >= super::queue::TURNED) {
                            // Words written stay in the field.
                            self.stop();
                        }
                    }
                    self.composer.keep();
                    return true;
                }
                // Into a folder, to name what is in it.
                TAB if self.composer.menu.is_some() => {
                    self.take_row(true, key.repeat);
                    return true;
                }
                // The file that says what the lit row does, where the caret
                // has nowhere to go.
                RIGHT if held & (modifiers::SHIFT | modifiers::OPTION | modifiers::CONTROL | modifiers::COMMAND) == 0 && self.composer.editor.at_end() && self.opens_said() => return true,
                // In a list or a block of code it is the text's.
                TAB if !option && !primary && key.modifiers & modifiers::CONTROL == 0 && self.composer.editor.tab(shift) => {
                    self.composer.recall = None;
                    self.after_edit();
                    return true;
                }
                TAB if shift && !option && !primary && key.modifiers & modifiers::CONTROL == 0 && self.next_access() => return true,
                TAB | RIGHT if !shift && !option && !primary && key.modifiers & modifiers::CONTROL == 0 && self.takes_proposed() => return true,
                // It goes on to the buttons then.
                TAB if super::stops::goes_on(key) && !self.composer.editor.in_item() => return false,
                UP | DOWN if option && !primary && !shift && self.moves_what_waits(key.code == UP) => {
                    let count = self.queued().len();
                    if let Some(id) = self.composer.changes().map(str::to_owned) {
                        let at = self.queued().iter().position(|(queued, _)| *queued == id).unwrap_or(0);
                        let to = if key.code == UP { at.saturating_sub(1) } else { (at + 1).min(count.saturating_sub(1)) };
                        if to != at && self.can("move") {
                            self.ask(J::obj().with("do", "move").with("id", id).with("place", to));
                        }
                    } else if let Some(editing) = &mut self.composer.editing {
                        editing.place = if key.code == UP { editing.place.saturating_sub(1) } else { (editing.place + 1).min(count) };
                    } else if !self.takes_up_last()
                        && let Some(id) = self.last_unsent()
                    {
                        self.dont_send(&id);
                    }
                    self.composer.keep();
                    return true;
                }
                UP | DOWN if !primary && !shift && !option => {
                    let older = key.code == UP;
                    if let Some(menu) = &mut self.composer.menu {
                        let n = menu.items.len().max(1);
                        menu.chosen = if older { (menu.chosen + n - 1) % n } else { (menu.chosen + 1) % n };
                        return true;
                    }
                    // What waits comes before what was said.
                    if older && self.composer.recall.is_none() && self.composer.editing.is_none() && self.composer.empty() && self.takes_up_last() {
                        self.composer.keep();
                        return true;
                    }
                    // In what was brought back, the caret goes to its first
                    // or last line before the arrow brings another.
                    let one_line = !self.composer.text().contains('\n');
                    let edge = if older { self.composer.editor.at_first_line(field, scale) } else { self.composer.editor.at_last_line(field, scale) };
                    if (one_line || self.composer.recall.is_some() && edge) && self.composer.editing.is_none() && self.recall(older) {
                        return true;
                    }
                }
                _ => {}
            }
            // ⌘Z in the empty field is the Undo that stands over it. A file
            // or a quote that was taken off comes back by it too: whichever
            // went last is the first.
            if primary && !option && key.base.eq_ignore_ascii_case("z") {
                if !shift && self.undo_by_key() && self.undone() >= self.composer.off_since() {
                    self.undo();
                    return true;
                }
                if self.composer.step_things(shift) {
                    self.after_edit();
                    return true;
                }
            }
            // ⌘S puts the draft aside in the project's list.
            if primary && !shift && !option && key.base.eq_ignore_ascii_case("s") {
                self.park();
                return true;
            }
            // ⌘⇧V pastes words as they are, a long paste too, as both peers
            // have it. On Linux Ctrl+Alt+V: its menus' Paste is Ctrl+Shift+V
            // and has the key first.
            let as_they_are = if cfg!(target_os = "linux") { option && !shift } else { shift && !option };
            if primary && as_they_are && key.base.eq_ignore_ascii_case("v") {
                self.composer.asked = Some(view.ask_pasteboard(true));
                return true;
            }
        }
        // A ! typed first makes the field a line to run (0.29, parity).
        let begins = super::panels::begins(self, key);
        let before = self.composer.text().to_owned();
        if !self.composer.editor.key(view, key, field, scale) {
            self.composer.warning = Some("A message says at most 1 MB.".into());
        }
        if self.composer.text() != before {
            self.composer.recall = None;
            self.composer.warning = None;
        }
        self.after_edit();
        if begins {
            super::panels::began(self);
        }
        true
    }

    /// Words typed or pasted in the field.
    pub fn insert(&mut self, text: &str) {
        if self.insert_on_card(text) || self.note_insert(text) {
            return;
        }
        let question = self.question_shown();
        if let Some(open) = self.panel.as_mut().filter(|_| !question) {
            let reply = open.panel.text(text);
            if self.panel_did(reply) {
                return;
            }
        }
        self.over_question();
        self.typed = Some(Instant::now());
        if self.writing_own() {
            let taken = self.field().insert(text);
            return self.own_written(taken);
        }
        if !self.composer.editor.insert(text) {
            self.composer.warning = Some("A message says at most 1 MB.".into());
        }
        self.composer.recall = None;
        self.after_edit();
    }

    /// Words pasted: a long text is a file of its own over the field, where
    /// the agent takes files, and in a block of code what it was pasted into.
    pub fn paste(&mut self, text: &str) {
        if self.paste_on_card(text) || self.pastes_over(text) {
            return;
        }
        let told = super::pills::Talked::told_on(text, self.route.name());
        // What nobody sees in it never comes in, and the person hears of it
        // while they still know where the words are from.
        let (text, unseen) = crate::chat::unseen::without(told.as_deref().unwrap_or(text));
        if self.pastes_key(&text) {
        } else if !self.writes_apart() && self.line_written().is_none() && self.composer.links_chosen(&text) {
            self.composer.recall = None;
            self.after_edit();
        } else {
            self.paste_seen(&text);
        }
        if unseen > 0 {
            let what = if unseen > 1 { format!("{unseen} characters nobody sees were") } else { "A character nobody sees was".to_owned() };
            self.composer.warning = Some(format!("{what} left out of what you pasted."));
        }
    }

    fn paste_seen(&mut self, text: &str) {
        if !self.helper() && !self.writes_apart() && !self.composer.editor.in_code() && self.line_written().is_none() && chips::long_paste(text) && self.attach_pasted(text) {
            self.composer.recall = None;
            self.after_edit();
            return;
        }
        self.insert(text);
        self.pasted_whole();
    }

    /// Reads the files of the chat's folder for "@", as the Files panel
    /// does: anew for each "@", since the agent makes files meanwhile. What
    /// is known is offered until then, and a reading that failed is made
    /// again, less and less often while the same "@" stays. For words that
    /// name files, as a draft of before does, they are read once. `others` tells the
    /// folders of the workspace beside the one the agent works in: their files
    /// come by the way there from it.
    pub fn read_files(&mut self, view: View, others: impl FnOnce(&str) -> Vec<(String, Call)>) {
        if let Some(coming) = &self.files_coming {
            match coming.try_recv() {
                Ok(Some(catalog)) => {
                    self.files = Some(std::sync::Arc::new(catalog));
                    (self.files_coming, self.files_due) = (None, None);
                    self.fill_menu();
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Ok(None) | Err(_) => {
                    let wait = Duration::from_secs(1 << self.files_failed.min(5));
                    self.files_failed += 1;
                    (self.files_coming, self.files_due) = (None, Some(Instant::now() + wait));
                    view.waker().wake_after(wait + Duration::from_millis(2));
                    self.fill_menu();
                }
            }
            return;
        }
        let at = match self.composer.token() {
            Some((Naming::File, at, _)) => at,
            _ if self.names_files() => usize::MAX,
            _ => {
                self.files_at = None;
                return;
            }
        };
        if self.files_at.replace(at) != Some(at) {
            (self.files_due, self.files_failed) = (Some(Instant::now()), 0);
        }
        let folder = self.conv.folder().to_owned();
        if self.files_due.is_none_or(|at| Instant::now() < at) || folder.is_empty() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.files_coming = Some(rx);
        let (route, waker) = (self.route.clone(), view.waker());
        let own = (String::new(), Call::list(self.terminal, &folder));
        let (ways, calls): (Vec<String>, Vec<Call>) = std::iter::once(own).chain(others(&folder)).unzip();
        let _ = std::thread::Builder::new().name("chat-files".into()).spawn(move || {
            let mut told = ways.into_iter().zip(crate::app::files::lists(&route, calls));
            let list = told.next().and_then(|(_, own)| own.ok()).map(|mut own| {
                for (way, other) in told {
                    own.paths.extend(other.into_iter().flat_map(|other| other.paths).map(|path| format!("{way}/{path}")));
                }
                own.paths = mentions::with_folders(own.paths);
                own
            });
            if tx.send(list).is_ok() {
                waker.wake();
            }
        });
    }

    pub(super) fn after_edit(&mut self) {
        self.written_anew();
        super::panels::edited(self);
        if self.composer.token().is_some_and(|(naming, ..)| naming != Naming::File) && self.composer.commands.is_none() && !self.composer.asked_commands {
            self.composer.asked_commands = true;
            self.ask(J::obj().with("do", "commands"));
        }
        self.follow_menu();
        self.composer.keep();
        self.say_unsent();
        self.say_draft(false);
    }

    /// Tells the chat's program what stands in the field once nothing was
    /// typed for a moment, or at once: every window and phone that shows
    /// the chat has the same draft.
    pub fn say_draft(&mut self, now: bool) {
        // The words of a message that waits are no draft of the chat's: it is
        // there with them for everybody.
        if !self.can("draft") || !self.conv.ready || self.composer.changes().is_some() {
            return;
        }
        // Nothing is told while what 0.28 left waits to be weighed; once
        // the change of a waiting message that held it ends, it is.
        if self.composer.since.is_some() {
            if self.composer.editing.is_none() && !self.conv.drafts_new {
                self.conv.drafts_new = true;
                self.waker.wake_after(Duration::from_millis(1));
            }
            return;
        }
        let Some(since) = self.composer.unsaid else { return };
        if !now && since.elapsed() < SAY_DRAFT {
            self.waker.wake_after(SAY_DRAFT.saturating_sub(since.elapsed()) + Duration::from_millis(5));
            return;
        }
        self.composer.unsaid = None;
        let shared = self.composer.shared();
        let text = shared.text();
        if self.composer.synced.as_deref() == Some(text.as_str()) {
            return;
        }
        self.composer.synced = Some(text);
        let mut request = shared;
        request.set("do", "draft");
        self.ask(request);
    }

    /// The draft the chat's program told, by whoever wrote it: it stands in
    /// the field where nothing was written here since the last one, or it
    /// is the newer; else what is written here goes to the others. Against
    /// what 0.28 left in the field, the one that loses is put aside.
    pub fn heard_draft(&mut self) {
        if !self.conv.drafts_new || !self.conv.ready {
            return;
        }
        // One this field told is not answered yet: what is heard until then
        // can be the one it told before, as words sent since, and is no news.
        // The answer comes after the program told it on, and the last one it
        // told by then counts.
        if self.asked.iter().any(|(_, request)| request.str("do") == Some("draft")) {
            return;
        }
        self.conv.drafts_new = false;
        // What 0.28 left is weighed once no waiting message is being
        // changed: words of another device never stand in the field with
        // that message, which would send them along (`say_draft` weighs it
        // when the change ends).
        if self.composer.since.is_some() && self.composer.editing.is_some() {
            return;
        }
        let since = self.composer.since.take();
        let remote = self.conv.draft.clone().unwrap_or_else(J::obj);
        let mut theirs = J::obj().with("text", remote.str("text").unwrap_or_default());
        for (key, told) in [("quotes", remote.arr("quotes").to_vec()), ("files", chips::files_told(&remote)), ("secrets", remote.arr("secrets").to_vec())] {
            if !told.is_empty() {
                theirs.set(key, J::Arr(told));
            }
        }
        if remote.flag("anew") {
            theirs.set("anew", true);
        }
        let text = theirs.text();
        let ours = self.composer.shared().text();
        // A program that told no draft has none to take the field's place:
        // one started anew, or one that keeps none (0.30.2).
        let told = self.conv.draft.is_some();
        if text == ours {
            self.composer.synced = Some(text);
            if since.is_some() {
                self.composer.keep_anew();
            }
            return;
        }
        // The program's copy of what this window kept before 0.28 changed
        // or sent it is never taken again, and nothing of it is lost.
        let stale = since.as_deref().is_some_and(|was| !was.is_empty() && remote.str("text") == Some(was));
        let takes = told && !stale && self.composer.takes_theirs(remote.num("at").unwrap_or(0.));
        // Words here the program never had lose only to a newer draft, and
        // are put aside then (0.30.2).
        let unsynced = self.composer.synced.as_deref() != Some(ours.as_str()) && self.composer.synced_before.as_deref() != Some(ours.as_str());
        self.composer.synced_before = None;
        let loser = match (&since, takes) {
            (None, true) => (unsynced && !self.composer.empty()).then(|| self.composer.draft()),
            (None, false) => None,
            (Some(_), true) => (!self.composer.empty()).then(|| self.composer.draft()),
            (Some(_), false) => (!stale && !chips::says_nothing(&theirs)).then(|| theirs.clone()),
        };
        let mut aside = false;
        if let Some(loser) = loser {
            match self.put_aside(loser) {
                // Whichever it was, another device's or what 0.28 left of
                // this window's own: one sentence that blames neither.
                Ok(()) => {
                    aside = takes;
                    self.composer.say("Two versions of this draft differed: the newer stands here, the other was put aside (/drafts).".into());
                }
                // Neither is ever dropped: both stand in the field.
                Err(why) => {
                    self.composer.add(&theirs);
                    self.restore_files();
                    self.composer.keep();
                    let line = if self.composer.project.is_none() {
                        "Two versions of this draft differed, and a chat of no project puts none aside: both stand here.".to_owned()
                    } else {
                        format!("Two versions of this draft differed, and the other could not be put aside: both stand here. {why}")
                    };
                    self.composer.say(line);
                    self.composer.unsaid.get_or_insert_with(Instant::now);
                    self.say_draft(true);
                    return;
                }
            }
        }
        if takes {
            // Files of this computer stay with the field, unless they went
            // aside with what stood here.
            let local: Vec<File> = if aside { Vec::new() } else { self.composer.files.iter().filter(|f| !f.there).cloned().collect() };
            self.composer.take(&theirs);
            self.no_answer();
            self.composer.files.splice(0..0, local);
            self.composer.find_places();
            self.composer.synced = Some(text);
            self.composer.keep();
            self.composer.unsaid = None;
        } else {
            // What 0.28 left stands: kept as this version keeps a draft.
            if since.is_some() {
                self.composer.keep_anew();
            }
            self.composer.unsaid.get_or_insert_with(Instant::now);
            self.say_draft(true);
        }
    }

    /// The Terminal this chat follows shows another conversation now: the
    /// field is that one's, as kept for it (0.30.2). Words written for the
    /// one before are never lost with it: put aside, or here.
    pub fn conversation_changed(&mut self) {
        self.leave_plans(true);
        let mut next = Composer::new(self.session.as_deref());
        next.project = self.composer.project.clone();
        next.return_waits = self.composer.return_waits;
        // What was sent and not yet answered comes back here if it did not go.
        next.takes_sent(&mut self.composer);
        let before = std::mem::replace(&mut self.composer, next);
        self.restore_files();
        self.hand_over(before);
    }

    /// What the field of another conversation of this Terminal held: put
    /// aside in the project's list, or, where it cannot be, after what
    /// stands here; the field says which. Its own copy is let go of then.
    /// A waiting message being changed there is never sent here: what the
    /// field held of it, and what stood before it, go the same way.
    pub fn hand_over(&mut self, mut before: Composer) {
        self.composer.takes_sent(&mut before);
        let mut drafts = Vec::new();
        if !before.empty() {
            drafts.push(before.draft());
        }
        if let Some(editing) = before.editing.take() {
            drafts.push(editing.before);
        }
        drafts.retain(|draft| !chips::says_nothing(draft));
        // That it was to begin another one is done.
        drafts.iter_mut().for_each(|draft| drop(draft.remove("anew")));
        if drafts.is_empty() || drafts.len() == 1 && self.composer.text() == before.text() && self.composer.count() == before.count() {
            before.clear();
            before.keep();
            return;
        }
        let mut aside = true;
        for draft in &drafts {
            if self.put_aside(draft.clone()).is_err() {
                aside = false;
                self.composer.add(draft);
            }
        }
        if aside {
            self.composer.say("This Terminal shows another conversation now: what you wrote for the one before was put aside (/drafts).".into());
        } else {
            self.restore_files();
            self.composer.keep();
            self.composer.say("This Terminal shows another conversation now: what you wrote for the one before stands here.".into());
        }
        // Where this disk keeps them neither there nor here, they stay with
        // the other conversation as well.
        if aside || self.composer.is_sure() {
            before.clear();
            before.keep();
        }
        self.composer.unsaid.get_or_insert_with(Instant::now);
    }

    /// Opens a panel over the field in place of the one open, if any;
    /// `of` names it, for the control channel and for whether it is open.
    pub fn open_panel(&mut self, of: &'static str, mut panel: Box<dyn Panel>) {
        self.keep_note();
        panel.state(&self.conv.state);
        panel.follows(&self.conv);
        self.composer.menu = None;
        self.panel = Some(panel::Open { of, panel, keys: vec![], place: Rect::default(), pressed: false, reading: false });
    }

    /// Whether a point, in pixels, is on the panel.
    pub fn panel_at(&self, x: f64, y: f64) -> bool {
        self.panel.as_ref().is_some_and(|o| o.place.contains(x, y))
    }

    /// Does what the panel asked; whether it took the event.
    fn panel_did(&mut self, reply: panel::Reply) -> bool {
        for what in reply.does {
            match what {
                panel::Do::Ask(request) => {
                    let key = self.ask(request);
                    if let Some(open) = &mut self.panel {
                        // The last few are enough: an answer comes soon.
                        if open.keys.len() >= 16 {
                            open.keys.remove(0);
                        }
                        open.keys.push(key);
                    }
                }
                panel::Do::Then(then) => then(self),
                panel::Do::Close => self.panel = None,
            }
        }
        reply.taken
    }

    /// Reply: the first lines of a message, quoted in the field.
    pub fn reply(&mut self, id: &str) {
        let Some(item) = self.conv.get(id) else { return };
        let said = super::visual::said(item);
        let lines: Vec<&str> = said.lines().filter(|l| !l.trim().is_empty()).collect();
        if lines.is_empty() {
            return;
        }
        let mut text = lines.iter().take(REPLY_LINES).copied().collect::<Vec<_>>().join("\n");
        if lines.len() > REPLY_LINES {
            text.push_str("\n…");
        }
        let from = if item.kind == "user" { "You".to_owned() } else { self.conv.agent_name().to_owned() };
        // The whole message is about it: it stands over the words.
        self.fill(&Fill { over: true, ..Fill::quote(chips::Quote { from, text, ..chips::Quote::default() }) });
    }

    /// What another part puts in the field. In place of what stands there
    /// only where that could be put aside first: else nothing changes, and
    /// the field says why.
    pub fn fill(&mut self, fill: &Fill) {
        if fill.replace && !self.composer.empty() {
            self.park();
            if !self.composer.empty() {
                return;
            }
        }
        // Quotes go as far as the chat's program keeps them with a draft;
        // one past that goes as a file of its own, as a long paste does.
        let mut fill = fill.clone();
        let names = fill.local.iter().filter_map(|path| std::path::Path::new(path).file_name()?.to_str());
        fill.text = placed::unnumbered(&fill.text, names);
        let held: usize = if fill.replace { 0 } else { self.composer.quotes.iter().map(|q| q.text.len()).sum() };
        let mut room = crate::chat::TEXT_MAX.saturating_sub(held);
        let mut filed = Vec::new();
        fill.quotes.retain(|quote| {
            let fits = quote.text.len() <= room;
            if fits {
                room -= quote.text.len();
            } else {
                filed.push(quote.clone());
            }
            fits
        });
        let local = self.composer.fill(&fill);
        self.no_answer();
        self.attach_all(&local, fill.text.is_empty() && !fill.over);
        self.composer.find_places();
        for quote in &filed {
            self.attach_quote(quote);
        }
        self.composer.keep();
        self.say_draft(false);
    }

    /// A quote past what a draft may hold, as a file of its own in the
    /// field: its source and words, to read or to put back as words.
    pub(super) fn attach_quote(&mut self, quote: &chips::Quote) {
        let words = quote.markdown();
        let kept = if self.helper() { None } else { chips::keep_pasted(&words) };
        let Some(mut file) = kept.and_then(|path| File::of(&path.to_string_lossy())) else {
            self.composer.warning = Some(format!("The quote of {} is too long to go with a message, and could not be kept as a file.", quote.from));
            return;
        };
        file.pasted = Some(words.lines().count().max(1));
        file.name = chips::quote_file_name(&quote.from);
        file.kind = "text/plain".into();
        self.attach_file(file);
    }

    /// Puts what stands in the field aside in the project's list, and
    /// empties it.
    pub fn park(&mut self) {
        // With nothing written, ⌘S takes up the only one put aside, else
        // shows them, as T3 Code's stash does.
        if self.composer.empty() {
            if self.panel.is_none()
                && let Some((computer, project)) = &self.composer.project
                && Parked::of(computer, project).drafts.len() == 1
            {
                return self.take_parked(0);
            }
            return self.show_parked();
        }
        // What stood before the waiting message being changed is in no
        // list: it would go with the field.
        if self.composer.editing.is_some() {
            self.composer.warning = Some("Send or put back the one being edited first.".into());
            return;
        }
        let Some((computer, project)) = self.composer.project.clone() else {
            self.composer.warning = Some("Only a chat of a project parks what is written.".into());
            return;
        };
        let mut parked = Parked::of(&computer, &project);
        let chat = self.conv.hello.str("chat").unwrap_or_default().to_owned();
        // A list that could not be read is never written over: what
        // stands in the field stays, and the field says why.
        match parked.park(self.composer.draft(), &chat) {
            Ok(()) => {
                self.composer.parked = parked.drafts.len();
                self.composer.clear();
                self.composer.keep();
                self.say_draft(true);
                self.composer.warning = None;
            }
            Err(why) => self.composer.warning = Some(why),
        }
    }

    /// Puts a draft aside in the project's list, as ⌘S does.
    fn put_aside(&mut self, draft: J) -> Result<(), String> {
        let Some((computer, project)) = self.composer.project.clone() else { return Err("This chat is of no project.".into()) };
        let mut parked = Parked::of(&computer, &project);
        let chat = self.conv.hello.str("chat").unwrap_or_default().to_owned();
        parked.park(draft, &chat)?;
        self.composer.parked = parked.drafts.len();
        Ok(())
    }

    /// Takes a parked draft up again; what stands in the field is parked
    /// in its place.
    pub fn take_parked(&mut self, at: usize) {
        // What stood before the waiting message being changed is in no
        // list: it would go with the field.
        if self.composer.editing.is_some() {
            self.composer.warning = Some("Send or put back the one being edited first.".into());
            return;
        }
        let Some((computer, project)) = self.composer.project.clone() else { return };
        let mut parked = Parked::of(&computer, &project);
        let chat = self.conv.hello.str("chat").unwrap_or_default().to_owned();
        let field = (!self.composer.empty()).then(|| self.composer.draft());
        let draft = match parked.take_up(at, field, &chat) {
            Ok(draft) => draft,
            Err(why) => {
                self.composer.warning = Some(why);
                return;
            }
        };
        self.composer.clear();
        let draft = self.composer.marked(draft);
        self.composer.take(&draft);
        self.no_answer();
        self.restore_files();
        // Let go of in the list once the field kept it.
        match self.composer.keep() {
            Kept::Failed => self.composer.warning = Some("It stays put aside as well: the field could not be kept on the disk.".into()),
            Kept::Nowhere => self.composer.warning = Some("It stays put aside as well: this field keeps nothing on the disk.".into()),
            Kept::Yes => {
                if parked.take(at).is_none() {
                    self.composer.warning = Some("It stays put aside as well: the list could not be written.".into());
                }
            }
        }
        self.composer.parked = parked.drafts.len();
        self.say_draft(false);
    }

    /// Whether a question stands where the panel `name` would open; its card
    /// says so then. Opened under it, unseen, a panel came up by itself once
    /// the question was answered, and had the keys.
    pub(super) fn question_in_place_of(&mut self, name: &str) -> bool {
        self.follow_ask();
        // A Helper's card gives way: its line is still there.
        self.put_helper_away();
        let stands = self.question_shown();
        if stands && let Some(a) = &mut self.asking {
            a.said = Some(format!("Answer this question first: it stands where {name} would open."));
        }
        stands
    }

    /// Shows the drafts put aside in the project over the field, or puts
    /// them away where they show.
    pub fn show_parked(&mut self) {
        if self.question_in_place_of("Drafts") {
            return;
        }
        if self.panel.as_ref().is_some_and(|o| o.of == super::drafts::OF) {
            self.panel = None;
            return;
        }
        let Some((computer, project)) = self.composer.project.clone() else {
            self.composer.warning = Some("Only a chat of a project puts drafts aside.".into());
            return;
        };
        self.open_panel(super::drafts::OF, Box::new(super::drafts::Drafts::new(&computer, &project)));
    }

    /// A press, a drag or a release in the dock; whether it was there.
    pub fn dock_mouse(&mut self, m: &Mouse, scale: f64) -> bool {
        if let Some(open) = &mut self.panel
            && (open.pressed || open.place.contains(m.x, m.y))
        {
            match m.kind {
                MouseKind::Down => open.pressed = true,
                MouseKind::Up => open.pressed = false,
                _ => {}
            }
            let place = open.place;
            let reply = open.panel.mouse(m, place);
            if m.kind == MouseKind::Down && open.panel.field().is_some() {
                self.selection = None;
            }
            self.panel_did(reply);
            return true;
        }
        let at = self.dock_at(m.x, m.y);
        let place = self.field_place();
        // The field for one's own words is in a row of its card.
        let field = at == Some(Press::Field) || self.field().field.dragging;
        let under = self.card_at(m.x, m.y);
        if !field && self.composer.drag.is_none() && let Some(pick) = under.clone().or_else(|| self.card_pressed.as_ref().filter(|_| m.kind == MouseKind::Up).map(|(_, pick)| pick.clone())) {
            // Pressed and let go on the same card: the next may have come
            // between.
            let ask = self.asking.as_ref().map(|a| a.ask.clone());
            match m.kind {
                MouseKind::Down if m.button == 0 => self.card_pressed = self.takes_press(&pick).then_some((ask, pick)),
                MouseKind::Up if m.button == 0 && self.card_pressed.take().is_some_and(|(on, pressed)| on == ask && Some(&pressed) == under.as_ref()) => {
                    self.card_press(&pick);
                }
                _ => {}
            }
            return true;
        }
        match m.kind {
            MouseKind::Down if m.button == 0 && at.as_ref().is_some_and(|press| self.not_meant(press)) => {
                self.dock_pressed = None;
                true
            }
            MouseKind::Down if m.button == 0 => {
                // Beside its words and between its buttons it is the field, too.
                let beside = at.is_none() && self.dock.card.contains(m.x, m.y) && !self.fieldless();
                let near = Mouse { x: crate::between(m.x, f64::from(place.x), f64::from(place.x + place.width - 1)), y: crate::between(m.y, f64::from(place.y), f64::from(place.y + place.height - 1)), ..*m };
                let (at, m) = if beside { (Some(Press::Field), &near) } else { (at, m) };
                if at == Some(Press::Field) {
                    // Words chosen in the conversation are let go of: Copy
                    // and Select All are the field's from here on.
                    self.selection = None;
                    // The line of a panel over it gives the keys back.
                    if let Some(open) = &mut self.panel {
                        open.panel.leave();
                    }
                    // One's own answer the field shows is written in once
                    // it is pressed.
                    if self.own_field().is_some() && !self.writing_own() {
                        self.write_own();
                    }
                    self.thing_pressed = self.thing_at(m.x, m.y, scale).filter(|_| m.clicks == 1 && m.modifiers & modifiers::SHIFT == 0).map(|thing| (thing, self.composer.editor.field.cursor));
                    self.field().mouse(m, place, scale);
                    self.pressed_elsewhere();
                    self.dock_pressed = None;
                    return true;
                }
                // A waiting message's card may be dragged to another place.
                if let Some(Press::Queued(id)) = &at
                    && self.can("move")
                {
                    self.composer.drag = Some(Drag { id: id.clone(), from: m.y, y: m.y, moved: false });
                }
                self.dock_pressed = at.clone();
                at.is_some() || self.dock.card.contains(m.x, m.y)
            }
            MouseKind::Dragged if self.field().field.dragging => {
                self.field().mouse_on(m, place, scale);
                self.pulls_field();
                true
            }
            MouseKind::Dragged if self.composer.drag.is_some() => {
                if let Some(drag) = &mut self.composer.drag {
                    drag.y = m.y;
                    drag.moved |= (m.y - drag.from).abs() > 4. * scale;
                }
                true
            }
            MouseKind::Up if m.button == 0 => {
                if self.field().field.dragging {
                    if self.field().carrying() {
                        self.thing_pressed = None;
                    }
                    self.field().mouse(m, place, scale);
                    self.pressed_elsewhere();
                    // Pressed and let go on one thing, with nothing chosen: it
                    // opens, and one writes on where one was.
                    if let Some((thing, caret)) = self.thing_pressed.take().filter(|_| self.composer.editor.field.selection().is_none())
                        && self.thing_at(m.x, m.y, scale).as_ref() == Some(&thing)
                    {
                        if self.opens_thing(&thing) {
                            self.composer.editor.field.set_cursor(caret, false);
                        }
                        self.open_thing(&thing);
                    }
                    return true;
                }
                if let Some(drag) = self.composer.drag.take().filter(|d| d.moved) {
                    self.dock_pressed = None;
                    let to = self.slot_landing(&drag);
                    let from = self.queued().iter().position(|(id, _)| *id == drag.id);
                    if from != Some(to) {
                        self.ask(J::obj().with("do", "move").with("id", drag.id).with("place", to));
                    }
                    return true;
                }
                let pressed = self.dock_pressed.take();
                match pressed.filter(|p| Some(p) == at.as_ref()) {
                    Some(press) => {
                        self.dock_press(press);
                        true
                    }
                    None => at.is_some(),
                }
            }
            _ => at.is_some() || self.dock.card.contains(m.x, m.y),
        }
    }

    /// Where a part of the dock is, for a menu under it.
    fn hit_place(&self, press: &Press) -> Rect {
        self.dock_hits.iter().find(|(p, _)| p == press).map_or(self.dock.card, |(_, r)| *r)
    }

    /// What a long conversation holds that Claude keeps nothing of any more,
    /// and whether it is compacted before the next message goes.
    pub(super) fn cold(&self) -> Option<(String, bool)> {
        let cold = self.conv.state.get("cold").filter(|_| self.can("shorten"))?;
        Some((format!("{}K", (cold.num("tokens")? / 1000.).round()), cold.flag("first")))
    }

    /// The same in words: what a press beside Send changes.
    pub fn cold_said(&self) -> Option<String> {
        self.cold().map(|(holds, first)| match first {
            true => format!("Send with all {holds} tokens, which are read again. It holds for your next chats, too"),
            false => format!("Compact these {holds} tokens before your message goes: Claude keeps nothing of them any more and would read all of it again. It holds for your next chats, too"),
        })
    }

    pub(super) fn dock_press(&mut self, press: Press) {
        match press {
            Press::Field => {}
            Press::Larger => self.composer.full = !self.composer.fills.get(),
            // What fills the conversation, where the agent tells it (0.30).
            Press::Room if super::panels::offered(&self.facts(), "context") => super::panels::open(self, "context"),
            Press::Room => self.toggle_about(super::reading::Anchor::Ring),
            Press::Shorten => {
                if let Some((_, first)) = self.cold() {
                    self.ask(J::obj().with("do", "shorten").with("first", !first));
                    // Said at once; the program says the same.
                    if let Some(cold) = self.conv.state.get("cold").cloned() {
                        self.conv.state.set("cold", cold.with("first", !first));
                    }
                }
            }
            Press::Plus if self.dock.folded => self.offer_folded(),
            Press::Plus => self.offer_added(),
            // One that changes in its Terminal shows the Terminal; a Helper's
            // never changes, nor does that of an agent asleep.
            Press::Model if self.model_locked() && self.conv.state.flag("follows") && !self.helper() && self.not_now("model").is_none() && self.sleeps().is_none() => {
                self.wants.push(Want::Terminal(self.terminal));
            }
            Press::Model if self.model_locked() => {}
            Press::Model => self.wants.push(Want::Menu(self.terminal, "model".into(), self.dock.model)),
            Press::Mode => self.wants.push(Want::Menu(self.terminal, "mode".into(), self.dock.mode)),
            Press::Access => {
                if let Some(access) = super::access::Access::of(&self.chosen_state()).filter(|a| !a.locked) {
                    let mut lines = access.menu();
                    lines.extend(access.plan_rows("fold:plan"));
                    lines.extend(access.begin_rows());
                    self.wants.push(Want::Pick(self.terminal, lines, Some(self.dock.access)));
                }
            }
            Press::Parked => self.show_parked(),
            Press::Resume(n) => self.resumes(n),
            Press::AllToResume => self.wants.push(Want::Slash(self.terminal, "/resume".into(), String::new())),
            // What is being said goes along.
            Press::Send if self.words_first(super::said::Asked::Send) => {}
            Press::Other if self.words_first(super::said::Asked::Other) => {}
            // Over a question, words of the field's own wait their turn, as
            // Return sends them there.
            Press::Send if self.question_shown() => {
                self.send_over_question();
            }
            Press::Send => self.send_or_answer(),
            // As ⌘Return does: the other way.
            Press::Other => {
                let adds = self.return_adds() || !self.working();
                self.send(adds);
            }
            Press::Stop => self.stop(),
            Press::Queued(id) | Press::Edit(id) => self.edit_queued(&id),
            Press::Whole(id) => self.open_waiting(id),
            Press::Unqueue(id) => self.take_out(&[id]),
            Press::Undo => self.undo(),
            Press::SendNow(id) => {
                self.ask(J::obj().with("do", "now").with("id", id));
                self.has_sent();
            }
            Press::ClearAll => {
                let all: Vec<String> = self.queued().into_iter().map(|(id, _)| id).collect();
                self.take_out(&all);
            }
            Press::MoreQueued => {
                self.composer.queue_open = !self.composer.queue_open;
                self.composer.keep();
            }
            Press::SendAll => self.send_all(),
            Press::Unfile(n) => {
                if let Some(file) = self.composer.unfile(n) {
                    // What was said of it goes with it.
                    if file.failed.is_some() {
                        self.composer.warning = None;
                    }
                    self.composer.keep();
                    self.say_draft(false);
                }
            }
            Press::MarkUp(n) => self.mark_up_file(n),
            Press::Look(n) => self.look_at_file(n),
            Press::TryFile(n) => self.try_file(n),
            Press::TryFiles => self.try_files(),
            Press::DontSend => self.composer.once = None,
            Press::Filed(n) => {
                let Some(file) = self.composer.files.get(n) else { return };
                let lines = chips::file_menu(file, n);
                let under = self.hit_place(&Press::Filed(n));
                self.wants.push(Want::Pick(self.terminal, lines, Some(under)));
            }
            Press::Unquote(n) => {
                if self.composer.unquote(n).is_some() {
                    self.composer.keep();
                    self.say_draft(false);
                }
            }
            Press::Quoted(n) => {
                let under = self.hit_place(&Press::Quoted(n));
                self.wants.push(Want::Pick(self.terminal, self.quote_menu(n), Some(under)));
            }
            Press::Menu(n) => {
                if let Some(menu) = &mut self.composer.menu {
                    menu.chosen = n;
                }
                self.take_row(false, false);
            }
            Press::Said => {
                self.opens_said();
            }
            Press::Go => {
                self.ask(J::obj().with("do", "go"));
                self.has_sent();
            }
            Press::Offer => self.take_offer(),
            Press::Unsent => self.move_here(),
            Press::Reach => self.wants.push(Want::Reach),
            Press::Approve => self.wants.push(Want::Approve(self.terminal)),
            Press::End => self.end_unheard(),
            Press::BringBack => self.wants.push(Want::BringBack(self.terminal)),
            Press::Sleep => self.wants.push(Want::Sleep(self.terminal)),
            Press::Says => self.says_all = !self.says_all,
            Press::EndGoal => self.end_goal(),
            Press::Compare => self.wants.push(Want::Compare(self.terminal)),
            Press::KeepOne => self.wants.push(Want::KeepOne(self.terminal)),
            Press::BranchBack => self.branch_back(),
            Press::BranchStays => self.branch_stays(),
            Press::NotAnew => self.bring_back(),
            Press::WaitOpen(id) => self.wait_opens(&id),
            Press::WaitDone(id) => self.wait_is_done(&id),
            Press::Helper(id) => self.show_helper(id),
            Press::Aloud(bar) => {
                let under = self.hit_place(&Press::Aloud(bar));
                self.read_bar(bar, under);
            }
            Press::Carried(does) => self.carried_press(does),
        }
    }

    /// Files of this computer, chosen by the person: they go with the
    /// message, or are named in a Helper's, where it can read them.
    fn choose_files(&mut self) {
        if self.helper() && self.route.remote() {
            self.composer.warning = Some("The Helper is on another computer, where it cannot read this one’s files.".into());
            return;
        }
        self.wants.push(Want::Choose { named: self.helper(), folders: self.takes_folders() });
    }

    /// What "+" opens: the panel of files, which has the folders too where one
    /// has both and the agent reads what is on this computer. Else each is a
    /// line of its own; a Helper elsewhere has only the folders there.
    fn offer_added(&mut self) {
        if self.takes_folders() {
            return self.choose_files();
        }
        let folder = (self.names_folders(), false, "fold:folder".to_owned());
        if self.helper() && self.route.remote() {
            return self.choose_folder();
        }
        let files = if self.helper() { "Add a File’s Path…" } else { "Add Pictures or Files…" };
        let plus = self.hit_place(&Press::Plus);
        self.wants.push(Want::Pick(self.terminal, vec![(files.to_owned(), false, "fold:files".to_owned()), folder], Some(plus)));
    }

    /// The line for a folder that is named in the words, by the computer it is
    /// on where that is another one.
    fn names_folders(&self) -> String {
        if self.route.remote() { format!("Add a Folder’s Path on {}…", self.route.name()) } else { "Add a Folder’s Path…".to_owned() }
    }

    fn choose_folder(&mut self) {
        self.wants.push(Want::Folder(self.terminal, true));
    }

    /// The chat whose folder is gone goes on in this one.
    pub(super) fn goes_on_in(&mut self, folder: &str) {
        self.ask(J::obj().with("do", "act").with("id", super::feed::NO_FOLDER).with("action", super::feed::CHOOSE_FOLDER).with("folder", folder));
    }

    /// Whether the panel that "+" opens has folders too: their paths go into
    /// the words, which only an agent of this computer can follow. The
    /// desktop's own dialog on Linux has files alone.
    pub(super) fn takes_folders(&self) -> bool {
        !cfg!(target_os = "linux") && !self.route.remote()
    }

    /// What "+" offers where the chips are folded into it, as on the
    /// phones: files, the model with its effort, and what the agent may do
    /// with planning first, or the agent's own mode.
    fn offer_folded(&mut self) {
        let state = &*self.chosen_state();
        let shown = |id: &str| state.arr("options").iter().find(|o| o.str("id") == Some(id)).filter(|o| !super::access::shut(o)).and_then(|o| o.str("shown").map(str::to_owned));
        let files = if self.helper() { "Add a File’s Path…" } else { "Add Pictures or Files…" };
        let mut lines = vec![(files.to_owned(), false, "fold:files".to_owned())];
        if !self.takes_folders() {
            lines.push((self.names_folders(), false, "fold:folder".to_owned()));
        }
        let mut rule = true;
        let mut group = |lines: &mut Vec<(String, bool, String)>| {
            if std::mem::take(&mut rule) {
                lines.push((String::new(), false, "-".to_owned()));
            }
        };
        if let Some(model) = shown("model") {
            group(&mut lines);
            let effort = shown("effort").filter(|e| !e.is_empty()).map_or(String::new(), |e| format!(" · {e}"));
            lines.push((format!("{}{effort}…", crate::app::text_field::visible(&model)), false, "fold:model".to_owned()));
        }
        match super::access::Access::of(state).filter(|a| !a.locked) {
            Some(access) => {
                lines.push((String::new(), false, "-".to_owned()));
                lines.extend(access.menu());
                if let Some((_, on, _)) = &access.plan {
                    lines.push(("Plan First".to_owned(), *on, "fold:plan".to_owned()));
                }
                lines.extend(access.begin_rows());
            }
            None => {
                if let Some(mode) = shown("mode") {
                    group(&mut lines);
                    lines.push((format!("{}…", crate::app::text_field::visible(&super::access::named(&mode))), false, "fold:mode".to_owned()));
                }
            }
        }
        let plus = self.hit_place(&Press::Plus);
        self.wants.push(Want::Pick(self.terminal, lines, Some(plus)));
    }

    /// A choice of a menu the chat asked the window for, by its key.
    pub fn picked(&mut self, key: &str) {
        let (what, n) = key.split_once(':').map_or((key, None), |(what, n)| (what, n.parse::<usize>().ok()));
        match (what, n) {
            ("fold", _) => match key.strip_prefix("fold:").unwrap_or_default() {
                "files" => self.choose_files(),
                "folder" => self.choose_folder(),
                "model" => self.wants.push(Want::Menu(self.terminal, "model".into(), self.hit_place(&Press::Plus))),
                "mode" => self.wants.push(Want::Menu(self.terminal, "mode".into(), self.hit_place(&Press::Plus))),
                "plan" => self.toggle_plan(),
                _ => {}
            },
            ("access", _) => {
                let id = key.strip_prefix("access:").unwrap_or_default().to_owned();
                self.choose("mode", &id);
            }
            // What every new chat of its profile may do from now on.
            ("begins", _) => {
                let access = key.strip_prefix("begins:").unwrap_or_default().to_owned();
                self.ask(J::obj().with("do", "begins").with("access", access));
            }
            ("look", _) => self.look_offer(key),
            ("over", _) => self.glance_picked(key),
            ("quote-from" | "quoted-in", _) => self.leads_back(key),
            ("key-words" | "unkey", _) => self.key_picked(key),
            ("mend", _) => self.mend(key),
            ("going", _) => self.going_picked(key),
            ("aloud", _) => self.read_speed(key),
            ("named", _) => self.which(key),
            ("spell", _) => self.spelled(key),
            ("park", _) => self.park(),
            ("parked", Some(n)) => self.take_parked(n),
            ("unfile", Some(n)) => self.dock_press(Press::Unfile(n)),
            ("unquote", Some(n)) => self.dock_press(Press::Unquote(n)),
            ("quote-words", Some(n)) => {
                if n < self.composer.quotes.len() {
                    let quote = self.composer.quotes.remove(n);
                    let now = self.composer.text().trim_end().to_owned();
                    let words = quote.markdown();
                    self.composer.set(&if now.is_empty() { words } else { format!("{words}\n{now}") });
                    self.composer.keep();
                    self.say_draft(false);
                }
            }
            ("read", Some(n)) => {
                if let Some(file) = self.composer.files.get(n).filter(|f| f.pasted_here()) {
                    self.wants.push(Want::Read(file.path.display().to_string()));
                }
            }
            ("unpaste", Some(n)) => {
                let Some(file) = self.composer.files.get(n).filter(|f| f.pasted_here()) else { return };
                match std::fs::read_to_string(&file.path) {
                    // The file stays where the field has no room for it.
                    Ok(words) if !self.composer.file_as_words(n, &words) => self.composer.warning = Some("A message says at most 1 MB.".into()),
                    Ok(_) => {
                        self.composer.keep();
                        self.say_draft(false);
                    }
                    Err(_) => self.composer.warning = Some("The pasted text is no longer there.".into()),
                }
            }
            _ => {}
        }
    }

    /// What the window's menus ask: the form, compacting, a new
    /// conversation. Going on as a Terminal while it works stops it first.
    pub fn act(&mut self, act: super::Act) {
        match act {
            super::Act::Form(chat) => {
                let form = if chat { "chat" } else { "terminal" };
                // Unless the turn goes on through it.
                if !chat && self.working() && !self.can("terminal") {
                    self.composer.warning = Some("Stopping it, then it goes on as a Terminal.".into());
                    self.form_after_stop = Some(form);
                    self.stop();
                } else {
                    self.ask(J::obj().with("do", "form").with("form", form));
                }
            }
            super::Act::Compact => {
                self.ask(J::obj().with("do", "compact"));
            }
            super::Act::Clear if self.can("anew") => self.begin_anew(""),
            super::Act::Clear => {
                self.ask(J::obj().with("do", "clear"));
            }
        }
    }

    /// Asks for the form that waited for the turn to stop, once it has.
    pub fn after_stop(&mut self) {
        if self.form_after_stop.is_some() && !self.working() {
            let form = self.form_after_stop.take().unwrap_or("terminal");
            self.composer.warning = None;
            self.ask(J::obj().with("do", "form").with("form", form));
        }
    }

    /// A choice of a menu the window showed for an option.
    pub fn choose(&mut self, option: &str, value: &str) -> String {
        if self.choose_for_it(option, value) {
            return String::new();
        }
        let key = self.ask(J::obj().with("do", "option").with("id", option).with("value", value));
        if option == "mode" && self.keeps_its_mode() {
            self.composer.warning = Some("Codex takes this with your next message; what it does now keeps what it had.".to_owned());
        }
        key
    }

    /// Codex is told what it may do with each turn it starts: one that runs
    /// keeps what it had.
    fn keeps_its_mode(&self) -> bool {
        !self.helper() && self.working() && self.conv.hello.str("agent") == Some("codex")
    }

    /// Planning first, turned on or off, as its row in the access chip's
    /// menu does.
    fn toggle_plan(&mut self) {
        if let Some((plan, on, back)) = super::access::Access::of(&self.chosen_state()).filter(|a| !a.locked).and_then(|a| a.plan) {
            self.choose("mode", if on { &back } else { &plan });
        }
    }

    /// The next of what the agent may do, as Shift-Tab goes round them in
    /// Claude Code's own field: Ask Before Edits, Accept Edits, Plan First, Auto,
    /// and back, those the agent has. Full Access is chosen in the menu
    /// only, never by a key pressed once too often. Whether it went on.
    pub fn next_access(&mut self) -> bool {
        let Some(access) = super::access::Access::of(&self.chosen_state()).filter(|a| !a.locked) else { return false };
        let mut round: Vec<String> = Vec::new();
        for kind in ["ask", "edits", "plan", "auto"] {
            let id = if kind == "plan" { access.plan.as_ref().map(|p| p.0.clone()) } else { access.choices.iter().find(|c| c.1 == kind).map(|c| c.0.clone()) };
            round.extend(id.filter(|id| access.takes(id)));
        }
        if round.len() < 2 {
            return false;
        }
        let now = match &access.plan {
            Some((id, true, _)) => Some(id.clone()),
            _ => access.choices.iter().find(|c| Some(c.1) == access.current).map(|c| c.0.clone()),
        };
        let next = match now.and_then(|now| round.iter().position(|id| *id == now)) {
            Some(n) => round[(n + 1) % round.len()].clone(),
            None => round[0].clone(),
        };
        self.choose(&access.option, &next);
        true
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::super::asking::tests::heard::{chat, hears};
    use super::*;
    use crate::app::as_jpeg::tests::{bitmap, folder};
    use std::os::unix::fs::PermissionsExt;

    /// The chat's program hears of a picture no model is shown once its JPEG
    /// is there, by that; and of one that none could be made of as of any
    /// file, which the field says.
    #[test]
    fn a_picture_no_model_is_shown_goes_on_its_way_as_its_jpeg() {
        let folder = folder("field");
        let place = |name: &str| folder.join(name).to_string_lossy().into_owned();
        for name in ["photo.bmp", "shut.tiff", "notes.txt"] {
            std::fs::write(place(name), bitmap()).unwrap();
        }
        std::fs::set_permissions(place("shut.tiff"), PermissionsExt::from_mode(0o000)).unwrap();
        let mut talk = chat();
        let told = |talk: &Talk| {
            let named = |request: &J| Some((request.str("name")?.to_owned(), request.str("type")?.to_owned()));
            talk.asked.iter().filter(|(_, request)| request.str("do") == Some("file")).filter_map(|(_, request)| named(request)).collect::<Vec<_>>()
        };
        talk.attach(&["photo.bmp", "shut.tiff", "notes.txt"].map(place));
        assert_eq!(told(&talk), [("notes.txt".to_owned(), "text/plain".to_owned())]);
        let made = || {
            talk.jpegs_came();
            !talk.composer.files.iter().any(File::jpeg_comes)
        };
        assert!(crate::patience::comes(made), "no JPEG came");
        let mut told = told(&talk);
        told.sort();
        assert_eq!(told, [("notes.txt", "text/plain"), ("photo.jpg", "image/jpeg"), ("shut.tiff", "application/octet-stream")].map(|(name, kind)| (name.to_owned(), kind.to_owned())));
        assert_eq!(talk.composer.warning.as_deref(), Some("shut.tiff goes as a file: no JPEG could be made of it."));
        let _ = std::fs::remove_dir_all(&folder);
    }

    fn waits(talk: &mut Talk) {
        let one = |id: &str, words: &str| format!(r#"{{"set":[{{"id":"{id}","kind":"user","at":1,"text":"{words}","state":"waiting"}}]}}"#);
        hears(talk, &[one("w1", "List the open issues"), one("w2", "Then the docs"), r#"{"state":{"can":["change","move","queue"],"held":"clone","queue":["w1","w2"]}}"#.into()]);
    }

    /// What was asked, without the keys.
    fn told(talk: &Talk) -> Vec<String> {
        let said = |request: &J| {
            let mut request = request.clone();
            request.remove("key");
            request.text()
        };
        talk.asked.iter().map(|(_, request)| said(request)).collect()
    }

    /// A message that waits is changed where it waits: it never leaves the
    /// queue, so that nothing of it is lost should this window go.
    #[test]
    fn a_waiting_message_is_changed_where_it_waits() {
        let mut talk = chat();
        waits(&mut talk);
        talk.composer.set("and the tests");
        talk.edit_queued("w1");
        assert_eq!((talk.composer.text(), told(&talk)), ("List the open issues", vec![format!(r#"{{"do":"change","id":"w1","by":"{}"}}"#, super::super::line::signed())]));
        // A second press asks nothing more.
        talk.change_on();
        assert_eq!(talk.asked.len(), 1);
        talk.composer.set("List the open pull requests");
        assert!(talk.send(false));
        assert_eq!(told(&talk)[1], r#"{"do":"edit","id":"w1","text":"List the open pull requests","files":[]}"#);
        // What stood in the field before is there again.
        assert_eq!((talk.composer.text(), talk.composer.editing.is_none()), ("and the tests", true));

        // Esc puts it back as it was; emptied, it does not go.
        talk.asked.clear();
        talk.edit_queued("w2");
        talk.composer.set("Then nothing");
        talk.put_back();
        assert_eq!((told(&talk)[1].as_str(), talk.composer.text()), (r#"{"do":"change","id":"w2","end":true}"#, "and the tests"));
        // It is only now put back: a press on it begins nothing yet.
        talk.edit_queued("w2");
        assert_eq!((talk.asked.len(), talk.composer.editing.is_none()), (2, true));
        talk.asked.clear();
        talk.edit_queued("w2");
        talk.composer.set("");
        assert!(!talk.send(false));
        assert_eq!((told(&talk)[1].as_str(), talk.composer.text()), (r#"{"do":"drop","id":"w2"}"#, "and the tests"));
    }

    /// Its line broke meanwhile: the program is told once more that it is
    /// being changed, else it would send it.
    #[test]
    fn a_message_being_changed_is_said_again_once_its_line_is_back() {
        let mut talk = chat();
        waits(&mut talk);
        talk.edit_queued("w2");
        talk.composer.set("Then the docs, too");
        talk.asked.clear();
        hears(&mut talk, &[r#"{"hello":1,"epoch":"e1","chat":"c"}"#.into(), r#"{"n":9,"ready":true}"#.into()]);
        assert_eq!(told(&talk), [format!(r#"{{"do":"change","id":"w2","by":"{}"}}"#, super::super::line::signed())]);
        assert_eq!(talk.composer.text(), "Then the docs, too");
    }

    /// It had gone by then: the field has what it had, and what was changed
    /// already is not lost.
    #[test]
    fn a_message_that_went_before_it_was_changed_leaves_what_was_written() {
        for (changed, text) in [(false, "and the tests"), (true, "List the pull requests\n\nand the tests")] {
            let mut talk = chat();
            waits(&mut talk);
            talk.composer.set("and the tests");
            talk.edit_queued("w1");
            if changed {
                talk.composer.set("List the pull requests");
            }
            let key = talk.asked[0].0.clone();
            hears(&mut talk, &[format!(r#"{{"re":"{key}","error":"It has gone already."}}"#)]);
            assert_eq!((talk.composer.text(), talk.composer.editing.is_none()), (text, true), "{changed}");
            assert!(talk.composer.warning.as_deref().is_some_and(|why| why.ends_with("What you wrote is still here.") == changed), "{:?}", talk.composer.warning);
        }
    }

    /// An agent that starts in its own Terminal has no field here, but for
    /// what waits as long as it is changed.
    #[test]
    fn a_start_in_a_terminal_has_a_field_only_for_what_is_changed() {
        let mut talk = chat();
        waits(&mut talk);
        let high = |talk: &Talk| talk.dock_height(600., 1., 700.);
        let with = high(&talk);
        hears(&mut talk, &[r#"{"state":{"then":"terminal"}}"#.into()]);
        assert!(talk.fieldless() && high(&talk) < with - 60.);
        talk.edit_queued("w1");
        assert!(!talk.fieldless() && high(&talk) == with);
        talk.put_back();
        assert!(talk.fieldless());
    }

    /// A long message has half of its chat to be written in, twenty rows at
    /// most and eight where that is less, and in a low Pane as many as leave
    /// what was said in sight; what is more scrolls.
    #[test]
    fn the_field_grows_with_a_long_message_to_half_of_the_chat() {
        let mut talk = chat();
        let mut rows = |lines: usize, room: f64| {
            talk.composer.set(&vec!["line"; lines].join("\n"));
            (talk.dock_height(600., 1., room) - 63.) / 21.
        };
        for (lines, room, are) in [(1, 900., 2.), (2, 900., 2.), (12, 900., 12.), (60, 900., 18.), (60, 2000., 20.), (60, 400., 8.), (60, 280., 4.), (60, 60., 2.), (9, 900., 9.)] {
            assert_eq!(rows(lines, room), are, "{lines} lines in {room} points");
        }
    }

    /// The corner of a long message gives it all of the chat but the last lines,
    /// and takes that back. What is written next starts as low as ever.
    #[test]
    fn the_corner_of_a_long_message_gives_it_nearly_all_of_the_chat() {
        let mut talk = chat();
        let rows = |talk: &Talk| (talk.dock_height(600., 1., 900.) - 63.) / 21.;
        let long = ["line"; 12].join("\n");
        talk.composer.set(&long);
        assert_eq!((rows(&talk), talk.composer.larger()), (12., "Larger Field"));
        talk.dock_press(Press::Larger);
        assert!(rows(&talk) > 30. && talk.composer.larger() == "Smaller Field", "{}", rows(&talk));
        talk.dock_press(Press::Larger);
        assert_eq!((rows(&talk), talk.composer.larger()), (12., "Larger Field"));
        // It is sent out of the large field, too: the next one is a line high.
        talk.dock_press(Press::Larger);
        assert!(rows(&talk) > 30.);
        assert!(talk.send(false));
        assert_eq!((rows(&talk), talk.composer.larger()), (2., "Larger Field"));
        // In a low Pane it leaves the least that is left of what was said.
        talk.composer.set(&long);
        talk.dock_press(Press::Larger);
        assert!(talk.dock_height(600., 1., 280.) <= 280., "{}", talk.dock_height(600., 1., 280.));
    }

    /// What was made for a chat is no word said in it: its field stays in the
    /// middle until something is, but not over that line in a low pane.
    #[test]
    fn a_chat_that_only_says_what_was_made_for_it_is_as_one_in_which_nothing_was_said() {
        let mut talk = chat();
        assert!(talk.fresh(600.) && talk.fresh(100.));
        hears(&mut talk, &[r#"{"n":3,"set":[{"id":"branch","kind":"note","at":0.875,"tone":"plain","text":"Made ms/login from main, in a folder of its own","of":"branch","branch":{"name":"ms/login","folder":"/w/login","from":"main"}}]}"#.into()]);
        assert!(talk.fresh(600.) && !talk.fresh(100.));
        hears(&mut talk, &[r#"{"n":4,"set":[{"id":"i1","kind":"user","at":1,"text":"Fix the login","state":"sent"}]}"#.into()]);
        assert!(!talk.fresh(600.));
    }

    /// Esc takes back what the agent has not processed: into an empty field
    /// also the message it only began to think about. It stands before what
    /// was written until then.
    #[test]
    fn what_a_stop_gives_back_stands_in_the_field_before_what_is_written_there() {
        for (written, take, stands) in [("", "all", "Fix the login\n\nand the docs"), ("meanwhile", "unread", "Fix the login\n\nand the docs\n\nmeanwhile")] {
            let mut talk = chat();
            hears(&mut talk, &[r#"{"state":{"phase":"working","can":["recall"]}}"#.into()]);
            talk.composer.set(written);
            talk.stop();
            let (key, asked) = talk.asked.last().unwrap().clone();
            assert_eq!(asked.str("take"), Some(take));
            hears(&mut talk, &[format!(r#"{{"re":"{key}","text":"Fix the login\n\nand the docs","files":[]}}"#)]);
            assert_eq!(talk.composer.text(), stands);
        }
        // Of a waiting message that is changed there nothing is lost either.
        let mut talk = chat();
        waits(&mut talk);
        hears(&mut talk, &[r#"{"state":{"can":["recall","change","queue"]}}"#.into()]);
        talk.edit_queued("w1");
        talk.stop();
        let (key, asked) = talk.asked.last().unwrap().clone();
        assert_eq!(asked.str("take"), Some("unread"));
        hears(&mut talk, &[format!(r#"{{"re":"{key}","text":"and the docs","files":[]}}"#)]);
        assert_eq!(talk.composer.text(), "List the open issues");
        talk.put_back();
        assert_eq!(talk.composer.text(), "and the docs");
        // Nothing came back; and an older program is asked for nothing.
        for can in [r#""recall""#, ""] {
            let mut talk = chat();
            hears(&mut talk, &[format!(r#"{{"state":{{"phase":"working","can":[{can}]}}}}"#)]);
            talk.stop();
            let (key, asked) = talk.asked.last().unwrap().clone();
            assert_eq!(asked.get("take").is_some(), !can.is_empty());
            hears(&mut talk, &[format!(r#"{{"re":"{key}"}}"#)]);
            assert!(talk.composer.empty() && talk.composer.warning.is_none());
        }
    }

    /// ↑ in an empty field takes back the last message that waits, to be
    /// changed: from the agent, which has not read it, and from the queue.
    #[test]
    fn up_takes_back_the_last_message_that_waits() {
        let unread = |at: u32| format!(r#"{{"set":[{{"id":"i1","kind":"user","at":1,"key":"k1","text":"Fix the login","state":"sent"}},{{"id":"i2","kind":"turn","at":2}},{{"id":"i3","kind":"user","at":{at},"key":"k3","turn":"i2","text":"and the docs","state":"sent","unread":true}}]}}"#);
        let mut talk = chat();
        hears(&mut talk, &[unread(3), r#"{"state":{"phase":"working","can":["unsend"]}}"#.into()]);
        assert!(talk.moves_what_waits(true) && talk.takes_up_last());
        assert_eq!(told(&talk), [r#"{"do":"drop","id":"i3","back":{"text":"and the docs","files":[]}}"#]);
        // It is asked for once, and is in the field as it is there.
        talk.pressed_below = None;
        assert!(talk.takes_up_last() && talk.asked.len() == 1 && talk.composer.empty());
        let key = talk.asked[0].0.clone();
        hears(&mut talk, &[r#"{"gone":["i3"]}"#.into(), format!(r#"{{"re":"{key}","text":"and the docs","files":[]}}"#)]);
        assert_eq!(talk.composer.text(), "and the docs");
        assert!(!talk.takes_up_last());
        // The agent had read it by then.
        let mut talk = chat();
        hears(&mut talk, &[unread(3), r#"{"state":{"phase":"working","can":["unsend"]}}"#.into()]);
        talk.takes_up_last();
        let key = talk.asked[0].0.clone();
        hears(&mut talk, &[format!(r#"{{"re":"{key}","error":"Claude Code has it already, so it cannot be taken back."}}"#)]);
        assert_eq!((talk.composer.empty(), talk.composer.warning.as_deref()), (true, Some("Claude Code has it already, so it cannot be taken back.")));
        // Of the two that wait the one said last, wherever that is.
        for (at, asked) in [(0, "change"), (9, "drop")] {
            let mut talk = chat();
            waits(&mut talk);
            hears(&mut talk, &[unread(at), r#"{"state":{"phase":"working","can":["unsend","change","queue"],"queue":["w1","w2"]}}"#.into()]);
            assert!(talk.takes_up_last());
            assert_eq!(talk.asked.last().unwrap().1.str("do"), Some(asked));
        }
        // Where none does, or an older program cannot give it back, ↑ is for
        // what was said.
        let mut talk = chat();
        hears(&mut talk, &[unread(3), r#"{"state":{"phase":"working"}}"#.into()]);
        assert!(!talk.takes_up_last() && !talk.moves_what_waits(true) && talk.recall(true));
    }

    /// Each request that depends on the folder says which one the person saw.
    #[test]
    fn what_is_sent_says_for_which_folder_it_was_written() {
        let mut talk = chat();
        hears(&mut talk, &[r#"{"state":{"folder":"/home/ada/Developer/orbit"}}"#.into()]);
        talk.composer.set("Fix the login");
        assert!(talk.send(false));
        assert_eq!(talk.asked.last().unwrap().1.str("in"), Some("/home/ada/Developer/orbit"));
    }
}

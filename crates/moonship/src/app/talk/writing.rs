//! What a person does in a chat's composer: writes, sends now or after,
//! stops, takes back what waits, brings back what was said with ↑, names a
//! file with "@" or a command with "/", and sends files along.

use super::composer::{File, Press, Shown};
use super::view::{Frame, Talk, Want};
use crate::app::{card::Paint, sidebar::Rect, theme::Theme};
use crate::chat::js::J;
use desktop::window::{Key, Mouse, MouseKind, View, modifiers};
use std::time::{Duration, Instant};

/// What the feed keeps of the height when much stands at the foot, and the
/// least a card is then, in points.
const FEED_LEAST: f64 = 120.;
/// What the feed keeps while an approval's command needs the room.
const FEED_LEAST_ASKED: f64 = 60.;
const CARD_LEAST: f64 = 116.;
/// Queued rows shown, when there is room.
const QUEUE_MOST: usize = 3;

/// Codes of the keys the composer reads itself.
const RETURN: u16 = 0x24;
const ENTER: u16 = 0x4c;
const ESCAPE: u16 = 0x35;
const TAB: u16 = 0x30;
const UP: u16 = 0x7e;
const DOWN: u16 = 0x7d;

impl Talk {
    /// How high the dock is for a column `width` points wide, `room`
    /// points high. The feed keeps at least 120 points; where that is too
    /// little, the queue is told in fewer rows first. An approval's command
    /// then gets its room before the feed and the plan: the feed down to
    /// 60, the plan away, and only then does the command scroll in its box.
    /// A question is cut instead, its inside scrolling.
    pub fn dock_height(&self, width: f64, scale: f64, room: f64) -> f64 {
        // The queue held after a turn that failed: said only while
        // something waits in it.
        let held = if self.conv.state.get("held").is_some() && !self.queued().is_empty() { 28. } else { 0. };
        self.card_width.set(width);
        self.code_room.set(None);
        self.plan_hidden.set(false);
        self.card_cap.set(None);
        let card = self.card_natural(width, scale);
        let question = self.question_shown();
        let queue = self.queued().len();
        let total = |rows: usize, cut: f64| {
            let cards = self.cards_height(width, scale);
            if question {
                // A question takes the composer's place.
                cards - cut - 8. + held
            } else {
                self.composer.height(width, queue, rows, scale) + held + cards - cut
            }
        };
        self.card_full.set(card);
        let mut rows = QUEUE_MOST;
        let mut most = (room - FEED_LEAST).max(0.);
        let mut height = total(rows, 0.);
        while height > most && !question && rows > 0 && queue > 0 && card > 0. {
            rows = rows.min(queue) - 1;
            height = total(rows, 0.);
        }
        self.queue_most.set(rows);
        if let Some(approval) = self.approval() {
            if height > most {
                most = (room - FEED_LEAST_ASKED).max(0.);
            }
            if height > most && self.plan_shown() {
                self.plan_hidden.set(true);
                height = total(rows, 0.);
            }
            let full = approval.shown(None);
            if height > most && full > super::asking::CODE_LEAST {
                let over = ((height - most) / super::asking::ROW).ceil() as usize;
                self.code_room.set(Some(full.saturating_sub(over)));
                height = total(rows, 0.);
            }
            return height;
        }
        let least = CARD_LEAST;
        if height > most && card > least {
            let cut = (height - most).min(card - least);
            self.card_cap.set(Some(card - cut));
            height = total(rows, cut);
        }
        height
    }

    /// The messages that wait, oldest first: their ids and words.
    pub fn queued(&self) -> Vec<(String, String)> {
        self.conv
            .state
            .arr("queue")
            .iter()
            .filter_map(|id| id.as_str())
            .filter_map(|id| self.conv.get(id))
            .map(|item| (item.id.clone(), item.str("text").to_owned()))
            .collect()
    }

    fn working(&self) -> bool {
        self.conv.running().is_some() || matches!(self.conv.phase(), "working" | "asking" | "compacting" | "stopping" | "starting")
    }

    fn can(&self, what: &str) -> bool {
        self.conv.state.arr("can").iter().any(|c| c.as_str() == Some(what))
    }

    /// Draws what stands at the foot: the queue and the composer. Where the
    /// caret is, for the input method.
    pub fn paint_writing(&mut self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme) -> Option<Rect> {
        let fresh = self.conv.ready && self.conv.items.is_empty();
        let working = self.working();
        let empty = self.composer.empty();
        let files_ready = self.composer.files.iter().all(File::ready);
        let queued = self.queued();
        let held = self.conv.state.str("held").map(str::to_owned).filter(|_| !self.queued().is_empty());
        let approval = self.open_ask().is_some_and(|a| a.str("of") == "allow" && !super::asking::of_trust(a));
        let placeholder = if fresh {
            "What should it do?"
        } else if approval && self.refusable() {
            "Or tell it what to do instead"
        } else if self.composer.editing.is_some() {
            "Change what waits"
        } else if working && !approval {
            "Say something to add"
        } else {
            "Ask for the next step"
        };
        let state = self.conv.state.clone();
        // Pictures about to be sent are themselves, 44 points square.
        let side = (super::composer::THUMB * frame.scale).round() as usize;
        let thumbs: Vec<Option<u64>> = self
            .composer
            .files
            .iter()
            .map(|f| if f.picture() { self.pictures.want(&self.waker, &super::pictures::Source::File(f.path.to_string_lossy().into_owned()), side, side, 6. * frame.scale) } else { None })
            .collect();
        let shown = Shown {
            queued,
            thumbs,
            queue_most: self.queue_most.get(),
            held,
            fresh,
            can_send: !empty && files_ready && !(approval && self.composer.files.is_empty() && self.composer.text().trim().is_empty()),
            stop: working && empty && self.can("stop") && !approval,
            options: &state,
            full: self.full(),
            lost: self.lost.as_deref(),
            placeholder,
            who: self.held_by.as_ref().map(super::composer::HeldBy::who),
        };
        let mut heading = None;
        if fresh {
            let folder = self.conv.hello.str("folder").unwrap_or_default();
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
        // Drawn once the cards are, above the highest of them: a sign-in
        // bar of an agent signed out stands where it would.
        let head = |p: &mut Paint<'_, '_>, heading: Option<(Rect, String, String, i32, i32)>, top: i32| {
            let Some((line, lead, name, a, b)) = heading else { return };
            let line = Rect { y: line.y.min(top - frame.px(36.)), ..line };
            let c = &t.chrome;
            p.text(line, &lead, crate::app::glyphs::Style::Body, crate::app::renderer::Align::Start, c.secondary);
            p.text(Rect { x: line.x + a, width: b + frame.px(4.), ..line }, &name, crate::app::glyphs::Style::Strong, crate::app::renderer::Align::Start, c.label);
        };
        let foot = frame.dock.y + frame.dock.height - frame.px(18.);
        if self.question_shown() {
            // The question stands where the composer was; its own words are
            // written in its row.
            self.dock = Default::default();
            self.dock_hits = vec![];
            self.cards_place = Some((frame.column, foot + frame.px(8.)));
            let (hits, top) = self.paint_cards(p, t, frame.column, foot + frame.px(8.), false);
            head(p, heading, top);
            self.card_hits = hits;
            return self.own_caret;
        }
        let (dock, hits, caret) = self.composer.paint(p, t, frame.column, foot, &shown, self.dock_hover.as_ref(), self.focused);
        self.dock = dock;
        self.dock_hits = hits;
        self.cards_place = Some((frame.column, self.dock.top + frame.px(6.)));
        let (mut cards, top) = self.paint_cards(p, t, frame.column, self.dock.top + frame.px(6.), false);
        head(p, heading, top);
        if let Some((place, rows)) = self.composer.paint_menu(p, t, frame.column, self.dock.top) {
            // What lies under the menu is not pressed through it.
            let apart = |r: &Rect| r.x >= place.x + place.width || place.x >= r.x + r.width || r.y >= place.y + place.height || place.y >= r.y + r.height;
            cards.retain(|(_, card)| apart(card));
            self.dock_hits.extend(rows);
        }
        self.card_hits = cards;
        caret
    }

    /// What of a card is at a point, in pixels.
    pub fn card_at(&self, x: f64, y: f64) -> Option<super::asking::Pick> {
        self.card_hits.iter().find(|(_, r)| r.contains(x, y)).map(|(pick, _)| pick.clone())
    }

    /// The composer in words: its field and what it holds, its controls,
    /// and what waits.
    pub fn describe_writing(&self, out: &mut String) {
        use std::fmt::Write as _;
        let r = self.dock.field;
        let words = self.composer.text().replace('\n', "⏎");
        let files: Vec<String> = self.composer.files.iter().map(|f| format!("{}{}", f.name, if f.ready() { "" } else { " (on its way)" })).collect();
        let _ = writeln!(out, "talk-composer {} {} {} {} {} {words}{}", self.terminal, r.x, r.y, r.width, r.height, if files.is_empty() { String::new() } else { format!(" | files {}", files.join(", ")) });
        // Its caret, where it has the keys.
        if self.focused {
            let _ = writeln!(out, "talk-caret {} 0 0 0 0", self.terminal);
        }
        for (press, r) in &self.dock_hits {
            let name = match press {
                Press::Plus => "plus".to_owned(),
                Press::Model => "model".to_owned(),
                Press::Mode => "mode".to_owned(),
                Press::Send => "send".to_owned(),
                Press::Stop => "stop".to_owned(),
                Press::Queued(id) => format!("queued-{id}"),
                Press::Unqueue(id) => format!("unqueue-{id}"),
                Press::Unfile(n) => format!("unfile-{n}"),
                Press::Menu(n) => format!("menu-{n}"),
                Press::Go => "go".to_owned(),
                Press::Room => "room".to_owned(),
                Press::Field => continue,
            };
            let said = match press {
                Press::Menu(n) => self.composer.menu.as_ref().and_then(|m| m.items.get(*n)).map_or(String::new(), |i| i.0.clone()),
                Press::Model | Press::Mode => {
                    let id = if *press == Press::Model { "model" } else { "mode" };
                    let shown = |id: &str| self.conv.state.arr("options").iter().find(|o| o.str("id") == Some(id)).and_then(|o| o.str("shown")).unwrap_or_default().to_owned();
                    let mut said = shown(id);
                    // The model chip's effort, and who holds the chat with
                    // what its plan has left, where the window knows it.
                    if *press == Press::Model && let Some(held) = &self.held_by {
                        let account = if held.account.is_empty() { String::new() } else { format!(" · {}", held.account) };
                        let left = held.left.map_or_else(|| "-".to_owned(), |(left, tone)| format!("{left}% {}", format!("{tone:?}").to_lowercase()));
                        said = format!("{said} | {} | {}{account} | {left}", shown("effort"), held.agent.title());
                    }
                    said
                }
                Press::Room => self.fullness().unwrap_or_default(),
                _ => String::new(),
            };
            let _ = writeln!(out, "talk-dock {name} {} {} {} {} {said}", r.x, r.y, r.width, r.height);
        }
        if let Some(why) = &self.composer.warning {
            let _ = writeln!(out, "talk-warning {} 0 0 0 0 {why}", self.terminal);
        }
    }

    /// What in the dock is at a point, in pixels.
    /// The tokens the conversation holds, and how many it may, where the
    /// agent tells both.
    fn full(&self) -> Option<(f64, f64)> {
        let context = self.conv.state.get("context")?;
        Some((context.num("used")?, context.num("of")?)).filter(|(used, of)| *used > 0. && *of > 0.)
    }

    /// How full it is, in words.
    pub fn fullness(&self) -> Option<String> {
        self.full().map(|(used, of)| super::composer::fullness(used, of))
    }

    pub fn dock_at(&self, x: f64, y: f64) -> Option<Press> {
        self.dock_hits.iter().find(|(_, r)| r.contains(x, y)).map(|(press, _)| press.clone())
    }

    /// Takes an answer to something asked; whether to draw again.
    pub(super) fn answered(&mut self, request: &J, answer: &J) -> bool {
        let error = answer.str("error").map(str::to_owned);
        match request.str("do").unwrap_or_default() {
            "picture" => {
                let (more, new) = self.pictures.heard(request, answer);
                if let Some(more) = more {
                    self.ask(more);
                }
                new
            }
            "answer" => {
                if let Some(error) = error {
                    self.refused(request, error);
                }
                true
            }
            "send" | "edit" | "drop" | "go" | "option" | "stop" | "act" | "form" | "compact" | "clear" => {
                if let Some(error) = error {
                    self.composer.warning = Some(error);
                    // Words that did not go are where they were written.
                    if let Some(words) = request.str("text").filter(|text| !text.is_empty()) {
                        let since = self.composer.text();
                        let both = if since.is_empty() { words.to_owned() } else { format!("{words}\n\n{since}") };
                        self.composer.set(&both);
                        self.composer.keep();
                    }
                }
                true
            }
            "commands" => {
                let list = answer.arr("commands").iter().filter_map(|c| Some((c.str("name")?.to_owned(), c.str("about").unwrap_or_default().to_owned()))).collect();
                self.composer.commands = Some(list);
                self.composer.follow(None);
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
        let file = &self.composer.files[at];
        let (Some(id), true) = (file.id.clone(), file.sent < file.bytes) else { return };
        match file.part() {
            Some(data) => {
                let key = self.ask(J::obj().with("do", "part").with("file", id).with("data", data));
                self.composer.files[at].asking = Some(key);
            }
            None => self.composer.files[at].failed = Some("Could not be read".into()),
        }
    }

    /// Puts files with the next message, and sends them on their way.
    pub fn attach(&mut self, paths: &[String]) {
        for path in paths {
            let Some(file) = File::of(path) else { continue };
            if let Err(why) = crate::app::attached::admit(&self.composer.files, &file) {
                self.composer.warning = Some(why);
                continue;
            }
            let request = J::obj().with("do", "file").with("name", file.name.as_str()).with("type", file.kind.as_str()).with("bytes", file.bytes);
            self.composer.files.push(file);
            let key = self.ask(request);
            if let Some(last) = self.composer.files.last_mut() {
                last.asking = Some(key);
            }
        }
    }

    /// Sends what is written: now, read at the agent's next step while it
    /// works, or after, in the queue.
    pub fn send(&mut self, after: bool) {
        if let Some(id) = self.composer.editing.clone() {
            let text = self.composer.text().to_owned();
            self.ask(J::obj().with("do", "edit").with("id", id).with("text", text));
            self.composer.clear();
            self.composer.keep();
            return;
        }
        if self.composer.empty() {
            return;
        }
        if !self.composer.files.iter().all(File::ready) {
            self.composer.warning = Some("The files are still on their way.".into());
            return;
        }
        let text = self.composer.text().to_owned();
        let files: Vec<J> = self.composer.files.iter().filter_map(|f| f.id.clone()).map(J::from).collect();
        self.ask(J::obj().with("do", "send").with("text", text).with("files", J::Arr(files)).with("when", if after { "after" } else { "now" }));
        self.composer.clear();
        self.composer.keep();
        self.follow_end();
    }

    pub fn stop(&mut self) {
        let hard = self.can("hard");
        self.ask(J::obj().with("do", "stop").with("hard", hard));
    }

    /// What the person said in this chat, newest first.
    fn said(&self) -> Vec<String> {
        self.conv.items.iter().rev().filter(|i| i.kind == "user" && i.str("state") != "waiting").map(|i| i.str("text").to_owned()).filter(|t| !t.trim().is_empty()).collect()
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
        true
    }

    /// A key for the composer; whether it took it.
    pub fn key(&mut self, view: View, key: &Key, scale: f64) -> bool {
        if self.card_key(key, scale) {
            self.after_edit();
            return true;
        }
        self.typed = Some(Instant::now());
        let field = self.field_place();
        if self.writing_own() {
            let taken = self.field().key(view, key, field, scale);
            self.own_written(taken);
            return true;
        }
        let held = key.modifiers;
        let shift = held & modifiers::SHIFT != 0;
        let primary = held & modifiers::COMMAND != 0 || cfg!(target_os = "linux") && held & modifiers::CONTROL != 0;
        if !key.composing {
            match key.code {
                RETURN | ENTER if !shift => {
                    if !primary && self.composer.accept() {
                        self.composer.follow(None);
                    } else if !key.repeat {
                        self.send(primary);
                    }
                    self.composer.keep();
                    return true;
                }
                ESCAPE => {
                    if self.composer.menu.take().is_some() {
                    } else if self.composer.editing.is_some() {
                        self.composer.clear();
                    } else if let Some((_, draft)) = self.composer.recall.take() {
                        self.composer.set(&draft);
                    } else if self.composer.empty() && self.working() {
                        self.stop();
                    }
                    self.composer.keep();
                    return true;
                }
                TAB if self.composer.menu.is_some() => {
                    self.composer.accept();
                    self.composer.follow(None);
                    self.composer.keep();
                    return true;
                }
                UP | DOWN if !primary && !shift => {
                    let older = key.code == UP;
                    if let Some(menu) = &mut self.composer.menu {
                        let n = menu.items.len().max(1);
                        menu.chosen = if older { (menu.chosen + n - 1) % n } else { (menu.chosen + 1) % n };
                        return true;
                    }
                    let one_line = !self.composer.text().contains('\n');
                    if (one_line || self.composer.recall.is_some()) && self.recall(older) {
                        return true;
                    }
                }
                _ => {}
            }
        }
        let before = self.composer.text().to_owned();
        if !self.composer.editor.key(view, key, field, scale) {
            self.composer.warning = Some("A message says at most 1 MB.".into());
        }
        if self.composer.text() != before {
            self.composer.recall = None;
            self.composer.warning = None;
        }
        self.after_edit();
        true
    }

    /// Words typed or pasted in the field.
    pub fn insert(&mut self, text: &str) {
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

    /// Reads the files of the chat's folder for "@", as the Files panel
    /// does: anew for each "@", since the agent makes files meanwhile. What
    /// is known is offered until then, and a reading that failed is made
    /// again, less and less often while the same "@" stays.
    pub fn read_files(&mut self, view: View) {
        if let Some(coming) = &self.files_coming {
            match coming.try_recv() {
                Ok(Some(catalog)) => {
                    self.files = Some(std::sync::Arc::new(catalog));
                    (self.files_coming, self.files_due) = (None, None);
                    self.composer.follow(self.files.as_deref().map(|c| c.paths.as_slice()));
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Ok(None) | Err(_) => {
                    let wait = Duration::from_secs(1 << self.files_failed.min(5));
                    self.files_failed += 1;
                    (self.files_coming, self.files_due) = (None, Some(Instant::now() + wait));
                    view.waker().wake_after(wait + Duration::from_millis(2));
                }
            }
            return;
        }
        let Some((true, at, _)) = self.composer.token() else {
            self.files_at = None;
            return;
        };
        if self.files_at.replace(at) != Some(at) {
            (self.files_due, self.files_failed) = (Some(Instant::now()), 0);
        }
        let folder = self.conv.hello.str("folder").unwrap_or_default().to_owned();
        if self.files_due.is_none_or(|at| Instant::now() < at) || folder.is_empty() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.files_coming = Some(rx);
        let (route, terminal, waker) = (self.route.clone(), self.terminal, view.waker());
        let _ = std::thread::Builder::new().name("chat-files".into()).spawn(move || {
            use crate::review::files::{self, Answer, Call};
            let list = route.stream(false).ok().and_then(|s| files::run(s, route.remote(), Call::list(terminal, &folder)).ok());
            let list = list.and_then(|answer| if let Answer::List(catalog) = answer { Some(catalog) } else { None });
            if tx.send(list).is_ok() {
                waker.wake();
            }
        });
    }

    fn after_edit(&mut self) {
        if self.composer.token().is_some_and(|(files, _, _)| !files) && self.composer.commands.is_none() && !self.composer.asked_commands {
            self.composer.asked_commands = true;
            self.ask(J::obj().with("do", "commands"));
        }
        self.composer.follow(self.files.as_deref().map(|c| c.paths.as_slice()));
        self.composer.keep();
    }

    /// A press, a drag or a release in the dock; whether it was there.
    pub fn dock_mouse(&mut self, m: &Mouse, scale: f64) -> bool {
        let at = self.dock_at(m.x, m.y);
        let place = self.field_place();
        // The field for one's own words is in a row of its card.
        let field = at == Some(Press::Field) || self.field().field.dragging;
        let under = self.card_at(m.x, m.y);
        if !field && let Some(pick) = under.clone().or_else(|| self.card_pressed.as_ref().filter(|_| m.kind == MouseKind::Up).map(|(_, pick)| pick.clone())) {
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
            MouseKind::Down if m.button == 0 => {
                if at == Some(Press::Field) {
                    self.field().mouse(m, place, scale);
                    self.dock_pressed = None;
                    return true;
                }
                self.dock_pressed = at.clone();
                at.is_some() || self.dock.card.contains(m.x, m.y)
            }
            MouseKind::Dragged if self.field().field.dragging => {
                self.field().mouse(m, place, scale);
                true
            }
            MouseKind::Up if m.button == 0 => {
                if self.field().field.dragging {
                    self.field().mouse(m, place, scale);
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

    fn dock_press(&mut self, press: Press) {
        match press {
            Press::Field => {}
            Press::Room => self.reading.toggle_about(super::reading::Anchor::Ring),
            Press::Plus => self.wants.push(Want::Choose),
            Press::Model => self.wants.push(Want::Menu(self.terminal, "model".into(), self.dock.model)),
            Press::Mode => self.wants.push(Want::Menu(self.terminal, "mode".into(), self.dock.mode)),
            Press::Send => {
                if !self.instead() {
                    self.send(false);
                }
            }
            Press::Stop => self.stop(),
            Press::Queued(id) => {
                if let Some(item) = self.conv.get(&id) {
                    let text = item.str("text").to_owned();
                    self.composer.set(&text);
                    self.composer.editing = Some(id);
                }
            }
            Press::Unqueue(id) => {
                self.ask(J::obj().with("do", "drop").with("id", id));
            }
            Press::Unfile(n) => {
                if n < self.composer.files.len() {
                    self.composer.files.remove(n);
                }
            }
            Press::Menu(n) => {
                if let Some(menu) = &mut self.composer.menu {
                    menu.chosen = n;
                }
                self.composer.accept();
                self.composer.follow(None);
                self.composer.keep();
            }
            Press::Go => {
                self.ask(J::obj().with("do", "go"));
            }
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
    pub fn choose(&mut self, option: &str, value: &str) {
        self.ask(J::obj().with("do", "option").with("id", option).with("value", value));
    }
}

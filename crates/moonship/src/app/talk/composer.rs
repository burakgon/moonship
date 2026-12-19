//! Where a person writes to the agent: the field, the files that go with
//! the message, the queue over it, the menus of files ("@") and of the
//! agent's commands ("/"), and the draft, which stays with the chat also
//! when the window closes.

use super::text;
use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    multiline::Editor,
    renderer::{Align, Mark},
    text_field::TextField,
    sidebar::Rect,
    theme::Theme,
};
pub use crate::app::attached::{File, THUMB};
use crate::app::attached;
use crate::chat::js::J;
use std::path::PathBuf;

/// The field's rows: at least two, at most eight before it scrolls.
const ROW: f64 = 21.;
const ROWS_LEAST: f64 = 2.;
const ROWS_MOST: f64 = 8.;
/// A queued message's row over the composer, and the menu's rows.
const QUEUED: f64 = 34.;
const MENU_ROW: f64 = 30.;
const MENU_WIDTH: f64 = 430.;

/// A menu over the field: files to name, or the agent's commands.
#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    pub files: bool,
    /// Where its "@" or "/" is in the field, and what was written after it.
    pub at: usize,
    pub query: String,
    /// What it offers: what is shown, beside it, and what goes in the field.
    pub items: Vec<(String, String, String)>,
    pub chosen: usize,
}

#[derive(Debug)]
pub struct Composer {
    pub editor: Editor,
    pub files: Vec<File>,
    /// The queued message being changed, by its id.
    pub editing: Option<String>,
    /// How far back ↑ went through what was said, and what was written
    /// before it did.
    pub recall: Option<(usize, String)>,
    pub menu: Option<Menu>,
    /// The agent's commands, once asked.
    pub commands: Option<Vec<(String, String)>>,
    pub asked_commands: bool,
    /// The chat the draft belongs to, and the draft as last kept.
    chat: Option<String>,
    kept: String,
    /// Why the last send did not go.
    pub warning: Option<String>,
}

/// Where drafts are kept: beside the restore file, a file for each chat.
fn draft_path(chat: &str) -> Option<PathBuf> {
    if chat.is_empty() || !chat.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return None;
    }
    Some(crate::restore::path()?.parent()?.join("drafts").join(format!("{chat}.txt")))
}

impl Composer {
    pub fn new(chat: Option<&str>) -> Composer {
        let text = chat.and_then(draft_path).and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        Composer {
            editor: Editor::chat(text.clone()),
            files: vec![],
            editing: None,
            recall: None,
            menu: None,
            commands: None,
            asked_commands: false,
            chat: chat.map(str::to_owned),
            kept: text,
            warning: None,
        }
    }

    pub fn text(&self) -> &str {
        &self.editor.field.value
    }

    pub fn empty(&self) -> bool {
        self.text().trim().is_empty() && self.files.is_empty()
    }

    /// Keeps the draft where it outlives the window.
    pub fn keep(&mut self) {
        if self.text() == self.kept {
            return;
        }
        let Some(path) = self.chat.as_deref().and_then(draft_path) else { return };
        let text = self.text().to_owned();
        if text.is_empty() {
            let _ = std::fs::remove_file(&path);
        } else if let Some(folder) = path.parent() {
            use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
            let _ = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder);
            let written = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&path).and_then(|mut f| {
                use std::io::Write;
                f.write_all(text.as_bytes())
            });
            if written.is_err() {
                return;
            }
        }
        self.kept = text;
    }

    /// Puts other words in the field, the cursor at their end.
    pub fn set(&mut self, text: &str) {
        self.editor = Editor::chat(text.to_owned());
        let end = self.editor.field.value.len();
        self.editor.field.set_cursor(end, false);
    }

    pub fn clear(&mut self) {
        self.set("");
        self.files.clear();
        self.editing = None;
        self.recall = None;
        self.menu = None;
        self.warning = None;
    }

    /// The "@" or "/" being written at the cursor, if one is: a file's name
    /// after an "@" that begins a word, a command after a "/" that begins
    /// the field.
    pub fn token(&self) -> Option<(bool, usize, String)> {
        token_in(&self.editor.field)
    }

    /// The menu for what is written now, from the files of the workspace and
    /// the agent's commands.
    pub fn follow(&mut self, files: Option<&[String]>) {
        let Some((is_files, at, query)) = self.token() else {
            self.menu = None;
            return;
        };
        let lower = query.to_lowercase();
        let items: Vec<(String, String, String)> = if is_files {
            files_named(files.unwrap_or_default(), &lower)
        } else {
            self.commands
                .iter()
                .flatten()
                .filter(|(name, _)| name.trim_start_matches('/').to_lowercase().starts_with(&lower))
                .take(8)
                .map(|(name, about)| (name.clone(), about.clone(), format!("{name} ")))
                .collect()
        };
        // The same one stays chosen where the files were read anew.
        let chosen = self.menu.as_ref().filter(|m| m.query == query && m.files == is_files).map_or(0, |m| {
            let was = m.items.get(m.chosen).and_then(|was| items.iter().position(|item| item.2 == was.2));
            was.unwrap_or(m.chosen).min(items.len().saturating_sub(1))
        });
        self.menu = Some(Menu { files: is_files, at, query, items, chosen });
    }

    /// Puts the chosen item of the menu in place of what was written for it.
    pub fn accept(&mut self) -> bool {
        let Some(menu) = self.menu.take() else { return false };
        let Some((_, _, insert)) = menu.items.get(menu.chosen).cloned() else { return false };
        let f = &mut self.editor.field;
        let cursor = f.cursor;
        f.set_cursor(menu.at, false);
        f.set_cursor(cursor, true);
        self.editor.insert(&insert);
        true
    }

    /// How high the dock is, in points: what stands over the composer, and
    /// the composer.
    /// `most` queued rows are shown, the rest told in a line.
    pub fn height(&self, width: f64, queued: usize, most: usize, scale: f64) -> f64 {
        self.card_height(width, scale) + queued.min(most) as f64 * (QUEUED + 6.) + if queued > most { 24. } else { 0. }
    }

    fn field_rows(&self, width: f64, scale: f64) -> f64 {
        let px = (width - 26.) * scale;
        (self.editor.rows(px.max(1.) as i32, scale) as f64).clamp(ROWS_LEAST, ROWS_MOST)
    }

    /// The composer's card, in points.
    pub fn card_height(&self, width: f64, scale: f64) -> f64 {
        13. + if self.files.is_empty() { 0. } else { attached::height(&self.files, width - 24.) + 9. } + self.field_rows(width, scale) * ROW + 8. + 32. + 10.
    }
}

/// The "@" or "/" being written at the cursor of a field, if one is: a
/// file's name after an "@" that begins a word, a command after a "/" that
/// begins the field.
pub fn token_in(f: &TextField) -> Option<(bool, usize, String)> {
    if !f.composing.is_empty() || f.selection().is_some() {
        return None;
    }
    let before = &f.value[..f.cursor.min(f.value.len())];
    let start = before.rfind(|c: char| c.is_whitespace()).map_or(0, |i| i + before[i..].chars().next().map_or(1, char::len_utf8));
    let word = &before[start..];
    if let Some(query) = word.strip_prefix('@') {
        return Some((true, start, query.to_owned()));
    }
    if start == 0 && let Some(query) = word.strip_prefix('/') {
        return Some((false, 0, query.to_owned()));
    }
    None
}

/// The files whose names have what was written after "@", in lower case:
/// those that begin so first, the shortest first; at most eight. What each
/// shows, beside it, and what goes in the field.
pub fn files_named(files: &[String], lower: &str) -> Vec<(String, String, String)> {
    let mut found: Vec<(usize, &String)> = files
        .iter()
        .filter_map(|path| {
            let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
            let rank = if name.starts_with(lower) {
                0
            } else if name.contains(lower) {
                1
            } else if path.to_lowercase().contains(lower) {
                2
            } else {
                return None;
            };
            Some((rank * 10_000 + path.len(), path))
        })
        .collect();
    found.sort();
    found
        .into_iter()
        .take(8)
        .map(|(_, path)| {
            let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
            (name.to_owned(), folder.to_owned(), format!("@{path} "))
        })
        .collect()
}

/// Where the parts of the dock are, in pixels.
#[derive(Debug, Clone, Copy, Default)]
pub struct Dock {
    pub card: Rect,
    pub field: Rect,
    pub model: Rect,
    pub mode: Rect,
    /// The top of what stands over the composer.
    pub top: i32,
}

/// What a press in the dock does.
#[derive(Debug, Clone, PartialEq)]
pub enum Press {
    Field,
    Plus,
    Model,
    Mode,
    Send,
    Stop,
    /// A queued message: to change it, or to take it out.
    Queued(String),
    Unqueue(String),
    /// A file over the field, taken off.
    Unfile(usize),
    /// An item of the menu.
    Menu(usize),
    /// The held queue, sent.
    Go,
    /// How full the conversation is: it only says so.
    Room,
}

/// How full a conversation is, in words: `84K of 1M tokens · 8%`.
pub fn fullness(used: f64, of: f64) -> String {
    let short = |n: f64| match n {
        n if n >= 999_500. => format!("{}M", (n / 100_000.).round() / 10.),
        n if n >= 1000. => format!("{}K", (n / 1000.).round()),
        n => format!("{n}"),
    };
    format!("{} of {} tokens · {}%", short(used), short(of), (used / of * 100.).round())
}

/// Who a conversation is held by, as its model chip shows it: the agent,
/// the account's own name (none for the agent as it is installed), and
/// what the account's plan has left, from 0 to 100, in its tone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Who<'a> {
    pub agent: crate::agents::Agent,
    pub account: &'a str,
    pub left: Option<(f32, crate::app::marks::Tone)>,
}

/// Who holds a conversation, as the window knows it: `Who`, kept.
#[derive(Clone, Debug, PartialEq)]
pub struct HeldBy {
    pub agent: crate::agents::Agent,
    pub account: String,
    pub left: Option<(f32, crate::app::marks::Tone)>,
}

impl HeldBy {
    pub fn who(&self) -> Who<'_> {
        Who { agent: self.agent, account: &self.account, left: self.left }
    }
}

/// What the dock shows, as the chat knows it.
pub struct Shown<'a> {
    pub queued: Vec<(String, String)>,
    /// Each file's picture, where it is one and was made.
    pub thumbs: Vec<Option<u64>>,
    /// How many queued rows there is room for.
    pub queue_most: usize,
    pub held: Option<String>,
    pub fresh: bool,
    pub can_send: bool,
    pub stop: bool,
    pub options: &'a J,
    /// The tokens the conversation holds, and how many it may.
    pub full: Option<(f64, f64)>,
    pub lost: Option<&'a str>,
    pub placeholder: &'a str,
    /// Who it is held by, where that is known: the model chip shows the
    /// agent's tile, and the account and what it has left.
    pub who: Option<Who<'a>>,
}

impl Composer {
    /// Lays out and draws the dock; where its parts are and what can be
    /// pressed. `foot` is the bottom of the dock, `column` the column.
    #[allow(clippy::too_many_arguments)]
    pub fn paint(&self, p: &mut Paint<'_, '_>, t: &Theme, column: Rect, foot: i32, shown: &Shown<'_>, hover: Option<&Press>, focused: bool) -> (Dock, Vec<(Press, Rect)>, Option<Rect>) {
        let scale = p.scale;
        let px = |v: f64| (v * scale).round() as i32;
        let c = &t.chrome;
        let width = f64::from(column.width) / scale;
        let card_h = px(self.card_height(width, scale));
        let mut card = Rect { x: column.x, y: foot - card_h, width: column.width, height: card_h };
        if shown.fresh {
            card.y = foot - (foot - column.y) / 2 - card_h / 2 + px(20.);
        }
        let mut hits = vec![];
        // The queue, over the composer, the oldest first.
        let mut y = card.y - px(6.);
        let most = shown.queue_most;
        let rows: Vec<&(String, String)> = shown.queued.iter().take(most).collect();
        if shown.queued.len() > most {
            y -= px(24.);
            let more = match (most, shown.queued.len() - most) {
                (0, 1) => "A message waits".to_owned(),
                (0, n) => format!("{n} messages wait"),
                (_, n) => format!("{n} more wait"),
            };
            p.text(Rect { x: column.x + px(12.), y, width: column.width, height: px(20.) }, &more, Style::Message, Align::Start, c.tertiary);
            y -= px(4.);
        }
        for (id, words) in rows.iter().rev() {
            let r = Rect { x: column.x, y: y - px(QUEUED), width: column.width, height: px(QUEUED) };
            let editing = self.editing.as_deref() == Some(id.as_str());
            p.fill(r, 11., tint(c.label, if editing { 0x1a } else { 0x0d }));
            let first = words.lines().next().unwrap_or_default();
            let wait = if shown.held.is_some() { "Held" } else if editing { "Changing" } else { "Waits" };
            let ww = px(text::wide(Style::Message, wait));
            let x_box = Rect { x: r.x + r.width - px(12. + 13.), width: px(13.), ..r };
            p.text(Rect { x: r.x + px(12.), width: r.width - px(24.) - ww - px(30.), ..r }, first, Style::Quiet, Align::Start, c.label);
            p.text(Rect { x: x_box.x - px(10.) - ww, width: ww + 2, ..r }, wait, Style::Message, Align::Start, c.secondary);
            let lit = hover == Some(&Press::Unqueue(id.clone()));
            p.sized(x_box, Icon::Close, 13., if lit { c.label } else { c.secondary });
            hits.push((Press::Unqueue(id.clone()), Rect { x: x_box.x - px(6.), width: px(25.), ..r }));
            hits.push((Press::Queued(id.clone()), r));
            y = r.y - px(6.);
        }
        if let Some(why) = &shown.held {
            let r = Rect { x: column.x, y: y - px(28.), width: column.width, height: px(24.) };
            let go = "Send Now";
            let gw = px(text::wide(Style::Section, go));
            p.text(Rect { x: r.x + px(12.), width: r.width - gw - px(30.), ..r }, why, Style::Message, Align::Start, c.status[2]);
            let b = Rect { x: r.x + r.width - gw - px(12.), width: gw + 2, ..r };
            p.text(b, go, Style::Section, Align::Start, if hover == Some(&Press::Go) { t.accent() } else { c.label });
            hits.push((Press::Go, b));
            y = r.y;
        }
        let top = y;
        // The composer's card.
        let dark = t.is_dark();
        p.marks.push(Mark::Shadow { x: card.x, y: card.y + px(6.), width: card.width as u16, height: card.height as u16, radius: px(18.) as u16, soft: px(22.) as u16, color: if dark { [0, 0, 0, 0x26] } else { [0x1a, 0x26, 0x40, 0x14] } });
        let ring = px(0.5).max(1);
        p.fill(Rect { x: card.x - ring, y: card.y - ring, width: card.width + 2 * ring, height: card.height + 2 * ring }, 18.5, if dark { c.edge } else { [0, 0, 0, 0x12] });
        p.fill(card, 18., tint(super::view::composer_face(t), 0xff));
        let mut inner_y = card.y + px(13.);
        // Files over the field.
        if !self.files.is_empty() {
            let boxes = attached::paint(p, t, &self.files, &shown.thumbs, card.x + px(12.), inner_y, card.width - px(24.));
            hits.extend(boxes.into_iter().map(|(n, x_box)| (Press::Unfile(n), x_box)));
            inner_y += px(attached::height(&self.files, f64::from(card.width - px(24.)) / scale) + 9.);
        }
        let rows = self.field_rows(width, scale);
        let field = Rect { x: card.x + px(16.), y: inner_y, width: card.width - px(26.), height: px(rows * ROW) };
        let caret = self.editor.draw_focused(p, field, t, "", focused);
        if self.text().is_empty() && self.editor.field.composing.is_empty() && self.editor.heard.is_none() {
            p.text(Rect { height: px(ROW), ..field }, shown.placeholder, Style::Body, Align::Start, c.tertiary);
        }
        hits.push((Press::Field, field));
        // The line under the field: "+", the model with its effort, the
        // mode, and Send or Stop.
        let low = Rect { x: card.x + px(10.), y: card.y + card.height - px(10. + 32.), width: card.width - px(20.), height: px(32.) };
        let chip = Rect { height: px(28.), y: low.y + px(2.), ..low };
        let mut x = low.x - px(6.) + px(6.);
        let plus = Rect { x, width: px(31.), ..chip };
        if hover == Some(&Press::Plus) {
            p.fill(plus, 8., tint(c.label, 0x10));
        }
        p.sized(plus, Icon::Plus, 15., c.tertiary);
        hits.push((Press::Plus, plus));
        x += px(35.);
        let option = |id: &str| shown.options.arr("options").iter().find(|o| o.str("id") == Some(id)).cloned();
        let mut model = Rect::default();
        let mut mode = Rect::default();
        // In a narrow column the effort goes first, then the mode keeps only
        // its icon, then the model's name is cut.
        let model_o = option("model");
        let mode_o = option("mode");
        // An effort left as it is by default says nothing.
        let effort = option("effort").and_then(|e| e.str("shown").filter(|s| !s.is_empty()).map(str::to_owned));
        // How full the conversation is, where the agent tells it and there
        // is room for it.
        let full = shown.full.filter(|_| width >= 340.);
        let room = f64::from(card.x + card.width - px(10. + 32. + 8. + if full.is_some() { 30. } else { 0. } + crate::app::voice::room()) - x) / scale;
        // What cannot be chosen here says what it is, with no arrow.
        let arrow = |o: &Option<J>| if o.as_ref().is_some_and(|o| o.flag("locked")) { 0. } else { 6. + 11. };
        let (model_arrow, mode_arrow) = (arrow(&model_o), arrow(&mode_o));
        let chip_w = |name: &str, effort: Option<&str>, arrow: f64| 8. + text::wide(Style::Tab, name) + effort.map_or(0., |e| 6. + text::wide(Style::Entry, e)) + arrow + 8.;
        // The model's chip: the agent's tile, the model, its effort, and
        // who holds the conversation with what it has left, each 7 points
        // apart.
        let who = shown.who;
        let account = who.filter(|who| !who.account.is_empty()).map(|who| who.account);
        let left = who.and_then(|who| who.left);
        // The dot goes before an account's name; a ring alone follows the
        // name.
        let held = match (account, left) {
            (None, None) => None,
            (None, Some(_)) => Some(14.),
            (Some(a), _) => Some(text::wide(Style::Quiet, "·") + 7. + text::wide(Style::Quiet, a) + if left.is_some() { 7. + 14. } else { 0. }),
        };
        let model_chip_w = |name: &str, effort: Option<&str>, with_held: bool| {
            let arrow = if model_arrow > 0. { 7. + 10. } else { 0. };
            // A point to spare for the rounding of each word to pixels.
            9. + if who.is_some() { 16. + 7. } else { 0. } + text::wide(Style::Quiet, name) + effort.map_or(0., |e| 7. + text::wide(Style::Quiet, e)) + held.filter(|_| with_held).map_or(0., |w| 7. + w) + arrow + 8.
        };
        let model_name = model_o.as_ref().and_then(|o| o.str("shown")).unwrap_or_default().to_owned();
        let mode_name = mode_o.as_ref().and_then(|o| o.str("shown")).unwrap_or_default().to_owned();
        let has_model = model_o.is_some();
        let has_mode = mode_o.is_some();
        let mode_full = if has_mode { chip_w(&mode_name, None, mode_arrow) } else { 0. };
        let mode_icon = if has_mode { 8. + 15. + mode_arrow + 8. } else { 0. };
        let mut show_effort = effort.is_some();
        let mut show_held = held.is_some();
        let mut icon_mode = false;
        let model_w = |with: bool, with_held: bool| if has_model { model_chip_w(&model_name, if with { effort.as_deref() } else { None }, with_held) } else { 0. };
        // In a narrow column the account goes first, then the effort.
        if model_w(true, true) + 4. + mode_full > room {
            show_held = false;
            if model_w(true, false) + 4. + mode_full > room {
                show_effort = false;
                if model_w(false, false) + 4. + mode_full > room {
                    icon_mode = true;
                }
            }
        }
        let model_room = (room - 4. - if icon_mode { mode_icon } else { mode_full }).max(40.);
        if let Some(o) = &model_o {
            let effort = effort.as_deref().filter(|_| show_effort);
            let r = Rect { x, width: px(model_chip_w(&model_name, effort, show_held).min(model_room)), ..chip };
            paint_model_chip(p, t, r, (&model_name, effort), who, show_held, o.flag("locked"), hover == Some(&Press::Model));
            hits.push((Press::Model, r));
            model = r;
            x += r.width + px(4.);
        }
        if let Some(o) = &mode_o {
            // In a narrow column the mode keeps only its icon.
            let nw = if icon_mode { 15. } else { text::wide(Style::Tab, &mode_name) };
            let r = Rect { x, width: px(8. + nw + mode_arrow + 8.), ..chip };
            let locked = o.flag("locked");
            if hover == Some(&Press::Mode) && !locked {
                p.fill(r, 8., tint(c.label, 0x10));
            }
            let ink = if locked { c.tertiary } else { c.secondary };
            if icon_mode {
                p.sized(Rect { x: r.x + px(8.), width: px(15.), ..r }, Icon::Settings, 15., ink);
            } else {
                p.text(Rect { x: r.x + px(8.), width: px(nw) + 2, ..r }, &mode_name, Style::Tab, Align::Start, ink);
            }
            if !locked {
                p.sized(Rect { x: r.x + px(8. + nw + 6.), width: px(11.), ..r }, Icon::Down, 11., c.tertiary);
            }
            hits.push((Press::Mode, r));
            mode = r;
        }
        let send = Rect { x: card.x + card.width - px(10. + 32.), y: card.y + card.height - px(10. + 32.), width: px(32.), height: px(32.) };
        // The microphone, left of Send; while it listens here, its strip
        // over the line of controls.
        let here = self.editor.heard.is_some();
        let right = crate::app::voice::dock(p, t, card, top, send, here, tint(super::view::composer_face(t), 0xff));
        if crate::app::voice::covers(here) {
            hits.retain(|(press, _)| !matches!(press, Press::Plus | Press::Model | Press::Mode));
        }
        if let Some((used, of)) = full.filter(|_| !crate::app::voice::covers(here)) {
            let r = Rect { x: right - px(6. + 28.), y: send.y + px(2.), width: px(28.), height: px(28.) };
            let step = (used / of * f64::from(crate::app::icons::TURN)).round().clamp(1., f64::from(crate::app::icons::TURN)) as u8;
            let ink = if used >= of * 0.8 { c.status[2] } else if hover == Some(&Press::Room) { c.label } else { c.secondary };
            p.sized(r, Icon::Room(step), 16., ink);
            hits.push((Press::Room, r));
        }
        if shown.stop {
            p.fill(send, 16., tint(c.label, if hover == Some(&Press::Stop) { 0xdd } else { 0xff }));
            p.fill(Rect { x: send.x + px(10.), y: send.y + px(10.), width: px(12.), height: px(12.) }, 3., tint(t.background, 0xff));
            hits.push((Press::Stop, send));
        } else if shown.can_send {
            // The accent where Return sends, a little lighter under the
            // pointer; the quiet ground where it does nothing.
            let accent = t.accent();
            let ink = if hover == Some(&Press::Send) { std::array::from_fn(|i| accent[i].saturating_add((0xff - accent[i]) / 8)) } else { accent };
            p.fill(send, 16., tint(ink, 0xff));
            p.sized(send, Icon::Send, 16., [0xff; 3]);
            hits.push((Press::Send, send));
        } else {
            p.fill(send, 16., c.tile);
            p.sized(send, Icon::Send, 16., c.tertiary);
        }
        if let Some(why) = shown.lost {
            let r = Rect { x: card.x, y: top - px(24.), width: card.width, height: px(20.) };
            p.text(r, why, Style::Message, Align::Center, c.tertiary);
        } else if let Some(why) = &self.warning {
            let r = Rect { x: card.x, y: top - px(24.), width: card.width, height: px(20.) };
            p.text(r, why, Style::Message, Align::Center, c.status[2]);
        }
        (Dock { card, field, model, mode, top }, hits, focused.then_some(caret))
    }

    /// The menu of files or commands floats over what stands there, so it
    /// is drawn after all of that. `top` is where the dock begins. Where it
    /// is, and its rows.
    pub fn paint_menu(&self, p: &mut Paint<'_, '_>, t: &Theme, column: Rect, top: i32) -> Option<(Rect, Vec<(Press, Rect)>)> {
        let menu = self.menu.as_ref()?;
        let px = |v: f64| (v * p.scale).round() as i32;
        let (w, h) = menu_size(menu, column.width, p.scale);
        let r = Rect { x: column.x, y: top - px(8.) - h, width: w, height: h };
        let none = if menu.files { "No file of the workspace has that name." } else if self.commands.is_none() { "Asking the agent for its commands…" } else { "The agent has no such command." };
        Some((r, paint_menu_in(p, t, menu, r, none)))
    }
}

/// The model's chip: the agent's tile where who holds the conversation is
/// known, the model, its effort in the secondary colour, the account and
/// what it has left where `held`, and the chevron, each 7 points apart, on
/// the face of a control. Where it is too narrow, the model's name is cut.
#[allow(clippy::too_many_arguments)]
fn paint_model_chip(p: &mut Paint<'_, '_>, t: &Theme, r: Rect, (name, effort): (&str, Option<&str>), who: Option<Who<'_>>, held: bool, locked: bool, lit: bool) {
    let c = &t.chrome;
    let scale = p.scale;
    let px = |v: f64| (v * scale).round() as i32;
    // As wide as the chip's width counts them, so that a name that fits is
    // not cut; each drawn a pixel wider, so that no letter is.
    let wide = |style: Style, words: &str| px(text::wide(style, words));
    p.fill(r, 8., if lit && !locked { tint(c.label, 0x1c) } else { c.tile });
    let mut x = r.x + px(8.);
    if let Some(who) = who {
        let side = px(16.);
        crate::app::marks::tile(p, Rect { x, y: r.y + (r.height - side) / 2, width: side, height: side }, Some(who.agent), t);
        x += side + px(7.);
    }
    let account = who.filter(|who| held && !who.account.is_empty()).map(|who| who.account);
    let left = who.filter(|_| held).and_then(|who| who.left);
    // What follows the name, so that what is cut is the name.
    let after = effort.map_or(0, |e| px(7.) + wide(Style::Quiet, e))
        + if account.is_some() { px(7.) + wide(Style::Quiet, "·") } else { 0 }
        + account.map_or(0, |a| px(7.) + wide(Style::Quiet, a))
        + if left.is_some() { px(7. + 14.) } else { 0 }
        + if locked { 0 } else { px(7. + 10.) };
    let name_w = wide(Style::Quiet, name).min(r.x + r.width - px(8.) - after - x).max(px(10.));
    p.text(Rect { x, width: name_w + 1, ..r }, name, Style::Quiet, Align::Start, if locked { c.secondary } else { c.label });
    x += name_w;
    let word = |p: &mut Paint<'_, '_>, words: &str, ink: [u8; 3], x: &mut i32| {
        *x += px(7.);
        let w = wide(Style::Quiet, words);
        p.text(Rect { x: *x, width: w + 1, ..r }, words, Style::Quiet, Align::Start, ink);
        *x += w;
    };
    if let Some(effort) = effort {
        word(p, effort, c.secondary, &mut x);
    }
    if account.is_some() {
        word(p, "·", c.tertiary, &mut x);
    }
    if let Some(account) = account {
        word(p, account, c.secondary, &mut x);
    }
    if let Some((share, tone)) = left {
        x += px(7.);
        let ring = Rect { x, y: r.y + (r.height - px(14.)) / 2, width: px(14.), height: px(14.) };
        crate::app::marks::ring(p, ring, share / 100., tone, t);
        x += px(14.);
    }
    if !locked {
        p.sized(Rect { x: x + px(7.), width: px(10.), ..r }, Icon::Down, 10., c.tertiary);
    }
}

/// How wide and high a menu over a field is, in pixels, in a column so wide.
pub fn menu_size(menu: &Menu, column: i32, scale: f64) -> (i32, i32) {
    let px = |v: f64| (v * scale).round() as i32;
    (px(MENU_WIDTH).min(column), px(12. + MENU_ROW * menu.items.len().max(1) as f64))
}

/// Draws a menu of files or commands in `r`, as the composer and the New
/// Workspace card show one; where its rows are. `none` is said where it
/// has none.
pub fn paint_menu_in(p: &mut Paint<'_, '_>, t: &Theme, menu: &Menu, r: Rect, none: &str) -> Vec<(Press, Rect)> {
    {
        let scale = p.scale;
        let px = |v: f64| (v * scale).round() as i32;
        let c = &t.chrome;
        let mut hits: Vec<(Press, Rect)> = vec![];
        crate::app::card::small(r, 12., scale, t, p.marks);
        if menu.items.is_empty() {
            p.text(Rect { x: r.x + px(14.), y: r.y + px(6.), width: r.width - px(28.), height: px(MENU_ROW) }, none, Style::Entry, Align::Start, c.tertiary);
        }
        for (n, (name, aside, _)) in menu.items.iter().enumerate() {
            let row = Rect { x: r.x + px(6.), y: r.y + px(6. + MENU_ROW * n as f64), width: r.width - px(12.), height: px(MENU_ROW) };
            let chosen = n == menu.chosen;
            if chosen {
                // As in Search: the row in use stands out, quietly.
                p.fill(row, 7., c.focus_on_card());
            }
            let mut at = row.x + px(8.);
            if menu.files {
                p.sized(Rect { x: at, width: px(15.), ..row }, Icon::File, 15., c.secondary);
                at += px(15. + 10.);
            }
            let nw = px(text::wide(Style::Title, name));
            p.text(Rect { x: at, width: nw + 2, ..row }, name, Style::Title, Align::Start, c.label);
            p.text(Rect { x: at + nw + px(10.), width: row.x + row.width - at - nw - px(18.), ..row }, aside, Style::Message, Align::Start, if chosen { c.secondary } else { c.tertiary });
            hits.push((Press::Menu(n), row));
        }
        hits
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_at_or_a_slash_opens_its_menu_and_a_choice_takes_its_place() {
        let mut c = Composer::new(None);
        c.editor.insert("Look at @ren");
        let files = vec!["src/render.rs".to_owned(), "tests/render_test.rs".to_owned(), "README.md".to_owned()];
        c.follow(Some(&files));
        let menu = c.menu.clone().unwrap();
        assert!(menu.files);
        assert_eq!(menu.items.iter().map(|i| i.0.as_str()).collect::<Vec<_>>(), ["render.rs", "render_test.rs"]);
        assert!(c.accept());
        assert_eq!(c.text(), "Look at @src/render.rs ");
        // A slash names a command only at the start.
        c.set("not /com");
        c.follow(None);
        assert!(c.menu.is_none());
        c.set("/com");
        c.commands = Some(vec![("/compact".into(), "Keep a summary".into()), ("/review".into(), "Review".into())]);
        c.follow(None);
        assert_eq!(c.menu.as_ref().unwrap().items.len(), 1);
        assert!(c.accept());
        assert_eq!(c.text(), "/compact ");
    }

    #[test]
    fn a_ring_with_no_account_follows_the_name_with_no_dot_and_the_chip_ends_after_its_arrow() {
        let options = J::obj().with("options", J::Arr(vec![J::obj().with("id", "model").with("shown", "Claude Code")]));
        let c = Composer::new(None);
        // The words drawn in the model's chip, and how far it goes on after
        // its arrow, in pixels.
        let chip = |account: &str| {
            let mut marks = Vec::new();
            let mut p = Paint { marks: &mut marks, scale: 2. };
            let who = Who { agent: crate::agents::Agent::Claude, account, left: Some((40., crate::app::marks::Tone::Plain)) };
            let shown = Shown { queued: vec![], thumbs: vec![], queue_most: 0, held: None, fresh: true, can_send: false, stop: false, options: &options, full: None, lost: None, placeholder: "", who: Some(who) };
            let column = Rect { x: 0, y: 0, width: 1280, height: 1000 };
            let (_, hits, _) = c.paint(&mut p, &crate::app::theme::DARK, column, 1000, &shown, None, false);
            let r = hits.iter().find(|(press, _)| *press == Press::Model).unwrap().1;
            let inside = |x: i32| x >= r.x && x < r.x + r.width;
            let words: Vec<String> = marks.iter().filter_map(|m| if let Mark::Label { text, x, .. } = m { inside(*x).then(|| text.to_string()) } else { None }).collect();
            let arrow = marks.iter().filter_map(|m| if let Mark::Icon { icon: Icon::Down, x, side, .. } = m { inside(*x).then(|| x + i32::from(*side)) } else { None }).next_back().unwrap();
            (words, r.x + r.width - arrow)
        };
        // An account: its name after a dot, then the ring.
        let (words, named) = chip("Work");
        assert_eq!(words, ["Claude Code", "·", "Work"]);
        // None: the ring after the name, no dot, and no room kept for one.
        let (words, alone) = chip("");
        assert_eq!(words, ["Claude Code"]);
        assert!((alone - named).abs() <= 2, "{alone} {named}");
    }
}

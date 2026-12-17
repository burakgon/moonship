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
    sidebar::Rect,
    theme::Theme,
};
use crate::chat::js::J;
use std::path::PathBuf;

/// The field's rows: at least two, at most eight before it scrolls.
const ROW: f64 = 21.;
const ROWS_LEAST: f64 = 2.;
const ROWS_MOST: f64 = 8.;
/// A file's tile over the field, and a picture's own in it.
const TILE: f64 = 52.;
pub const THUMB: f64 = 44.;
/// A queued message's row over the composer, and the menu's rows.
const QUEUED: f64 = 34.;
const MENU_ROW: f64 = 30.;
const MENU_WIDTH: f64 = 430.;
/// The largest part of a file said at once: under 3 MB once in base64.
const PART: usize = 2 << 20;

/// A file that goes with the next message.
#[derive(Debug, Clone)]
pub struct File {
    pub name: String,
    pub kind: String,
    pub bytes: u64,
    pub path: PathBuf,
    /// Its id in the chat, once the program took it, and how much of it is
    /// there.
    pub id: Option<String>,
    pub sent: u64,
    pub failed: Option<String>,
    /// The key of the request under way for it.
    pub asking: Option<String>,
}

impl File {
    pub fn of(path: &str) -> Option<File> {
        let meta = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
        let name = std::path::Path::new(path).file_name()?.to_string_lossy().into_owned();
        Some(File { kind: kind_of(&name).into(), name, bytes: meta.len(), path: path.into(), id: None, sent: 0, failed: None, asking: None })
    }

    pub fn ready(&self) -> bool {
        self.id.is_some() && self.sent >= self.bytes && self.failed.is_none()
    }

    pub fn picture(&self) -> bool {
        self.kind.starts_with("image/")
    }

    /// The next part of it to say, from where it got to.
    pub fn part(&self) -> Option<String> {
        use std::io::{Read, Seek};
        let mut f = std::fs::File::open(&self.path).ok()?;
        f.seek(std::io::SeekFrom::Start(self.sent)).ok()?;
        let mut buf = vec![0; PART.min((self.bytes - self.sent) as usize)];
        f.read_exact(&mut buf).ok()?;
        Some(crate::resume::encoded(&buf))
    }
}

/// The type a file is said to be of, by its name.
fn kind_of(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or_default().to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "pdf" => "application/pdf",
        "txt" | "md" | "rs" | "swift" | "kt" | "py" | "js" | "ts" | "json" | "toml" | "yaml" | "yml" | "sh" | "log" | "csv" => "text/plain",
        _ => "application/octet-stream",
    }
}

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
        let f = &self.editor.field;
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

    /// The menu for what is written now, from the files of the workspace and
    /// the agent's commands.
    pub fn follow(&mut self, files: Option<&[String]>) {
        let Some((is_files, at, query)) = self.token() else {
            self.menu = None;
            return;
        };
        let lower = query.to_lowercase();
        let items: Vec<(String, String, String)> = if is_files {
            let mut found: Vec<(usize, &String)> = files
                .unwrap_or_default()
                .iter()
                .filter_map(|path| {
                    let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
                    let rank = if name.starts_with(&lower) {
                        0
                    } else if name.contains(&lower) {
                        1
                    } else if path.to_lowercase().contains(&lower) {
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
        } else {
            self.commands
                .iter()
                .flatten()
                .filter(|(name, _)| name.trim_start_matches('/').to_lowercase().starts_with(&lower))
                .take(8)
                .map(|(name, about)| (name.clone(), about.clone(), format!("{name} ")))
                .collect()
        };
        let chosen = self.menu.as_ref().filter(|m| m.query == query && m.files == is_files).map_or(0, |m| m.chosen.min(items.len().saturating_sub(1)));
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
        13. + if self.files.is_empty() { 0. } else { TILE + 9. } + self.field_rows(width, scale) * ROW + 8. + 32. + 10.
    }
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
    pub lost: Option<&'a str>,
    pub placeholder: &'a str,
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
            let mut x = card.x + px(12.);
            for (n, file) in self.files.iter().enumerate() {
                let label = file.name.clone();
                let size = if let Some(why) = &file.failed { why.clone() } else if file.ready() { bytes(file.bytes) } else { format!("{} %", (file.sent * 100).checked_div(file.bytes.max(1)).unwrap_or(0)) };
                // A picture is itself, 44 points square; another file its
                // symbol.
                let thumb = shown.thumbs.get(n).copied().flatten();
                let lead = if thumb.is_some() { 4. + THUMB + 9. } else { 11. + 15. + 9. };
                let w = px((text::wide(Style::Entry, &label).max(text::wide(Style::Note, &size)) + lead + 8.).min(240.));
                let tile = Rect { x, y: inner_y, width: w, height: px(TILE) };
                p.fill(tile, 11., tint(c.label, 0x14));
                match thumb {
                    Some(key) => p.marks.push(Mark::Picture { key, x: tile.x + px(4.), y: tile.y + px(4.), width: px(THUMB) as u16, height: px(THUMB) as u16 }),
                    None => p.sized(Rect { x: tile.x + px(11.), width: px(15.), ..tile }, if file.picture() { Icon::Picture } else { Icon::File }, 15., c.secondary),
                }
                let words = Rect { x: tile.x + px(lead), y: tile.y + px(9.), width: tile.width - px(lead + 8.), height: px(18.) };
                p.text(words, &label, Style::Entry, Align::Start, c.label);
                p.text(Rect { y: words.y + px(18.), height: px(14.), ..words }, &size, Style::Note, Align::Start, if file.failed.is_some() { c.status[4] } else { c.tertiary });
                let x_box = Rect { x: tile.x + tile.width - px(12.), y: tile.y - px(5.), width: px(17.), height: px(17.) };
                p.fill(x_box, 8.5, tint(c.label, 0xff));
                p.sized(x_box, Icon::Close, 11., t.background);
                hits.push((Press::Unfile(n), x_box));
                x += w + px(7.);
            }
            inner_y += px(TILE + 9.);
        }
        let rows = self.field_rows(width, scale);
        let field = Rect { x: card.x + px(16.), y: inner_y, width: card.width - px(26.), height: px(rows * ROW) };
        let caret = self.editor.draw_focused(p, field, t, "", focused);
        if self.text().is_empty() && self.editor.field.composing.is_empty() {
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
        let room = f64::from(card.x + card.width - px(10. + 32. + 8.) - x) / scale;
        // What cannot be chosen here says what it is, with no arrow.
        let arrow = |o: &Option<J>| if o.as_ref().is_some_and(|o| o.flag("locked")) { 0. } else { 6. + 11. };
        let (model_arrow, mode_arrow) = (arrow(&model_o), arrow(&mode_o));
        let chip_w = |name: &str, effort: Option<&str>, arrow: f64| 8. + text::wide(Style::Tab, name) + effort.map_or(0., |e| 6. + text::wide(Style::Entry, e)) + arrow + 8.;
        let model_name = model_o.as_ref().and_then(|o| o.str("shown")).unwrap_or_default().to_owned();
        let mode_name = mode_o.as_ref().and_then(|o| o.str("shown")).unwrap_or_default().to_owned();
        let has_model = model_o.is_some();
        let has_mode = mode_o.is_some();
        let mode_full = if has_mode { chip_w(&mode_name, None, mode_arrow) } else { 0. };
        let mode_icon = if has_mode { 8. + 15. + mode_arrow + 8. } else { 0. };
        let mut show_effort = effort.is_some();
        let mut icon_mode = false;
        let model_w = |with: bool| if has_model { chip_w(&model_name, if with { effort.as_deref() } else { None }, model_arrow) } else { 0. };
        if model_w(true) + 4. + mode_full > room {
            show_effort = false;
            if model_w(false) + 4. + mode_full > room {
                icon_mode = true;
            }
        }
        let model_room = (room - 4. - if icon_mode { mode_icon } else { mode_full }).max(40.);
        for which in ["model", "mode"] {
            let Some(o) = (if which == "model" { model_o.clone() } else { mode_o.clone() }) else { continue };
            let name = o.str("shown").unwrap_or_default().to_owned();
            let effort = (which == "model" && show_effort).then(|| effort.clone()).flatten();
            let icon = which == "mode" && icon_mode;
            let nw = if icon { 15. } else { text::wide(Style::Tab, &name) };
            let ew = effort.as_ref().map_or(0., |e| 6. + text::wide(Style::Entry, e));
            let arrow = if which == "model" { model_arrow } else { mode_arrow };
            let mut width = 8. + nw + ew + arrow + 8.;
            let mut nw = nw;
            if which == "model" && width > model_room {
                nw = (nw - (width - model_room)).max(10.);
                width = model_room;
            }
            let r = Rect { x, width: px(width), ..chip };
            let press = if which == "model" { Press::Model } else { Press::Mode };
            let locked = o.flag("locked");
            if hover == Some(&press) && !locked {
                p.fill(r, 8., tint(c.label, 0x10));
            }
            let ink = if locked { c.tertiary } else { c.secondary };
            if icon {
                p.sized(Rect { x: r.x + px(8.), width: px(15.), ..r }, Icon::Settings, 15., ink);
            } else {
                p.text(Rect { x: r.x + px(8.), width: px(nw) + 2, ..r }, &name, Style::Tab, Align::Start, ink);
            }
            if let Some(effort) = &effort {
                p.text(Rect { x: r.x + px(8. + nw + 6.), width: px(ew) + 4, ..r }, effort, Style::Entry, Align::Start, c.tertiary);
            }
            if !locked {
                p.sized(Rect { x: r.x + px(8. + nw + ew + 6.), width: px(11.), ..r }, Icon::Down, 11., c.tertiary);
            }
            hits.push((press.clone(), r));
            if which == "model" { model = r } else { mode = r }
            x += r.width + px(4.);
        }
        let send = Rect { x: card.x + card.width - px(10. + 32.), y: card.y + card.height - px(10. + 32.), width: px(32.), height: px(32.) };
        let button = c.label;
        if shown.stop {
            p.fill(send, 16., tint(button, if hover == Some(&Press::Stop) { 0xdd } else { 0xff }));
            p.fill(Rect { x: send.x + px(10.), y: send.y + px(10.), width: px(12.), height: px(12.) }, 3., tint(t.background, 0xff));
            hits.push((Press::Stop, send));
        } else {
            p.fill(send, 16., tint(button, if shown.can_send { 0xff } else { 0x47 }));
            p.sized(send, Icon::Send, 16., t.background);
            if shown.can_send {
                hits.push((Press::Send, send));
            }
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
        let scale = p.scale;
        let px = |v: f64| (v * scale).round() as i32;
        let c = &t.chrome;
        let mut hits = vec![];
        let shown_items = menu.items.len().max(1);
        let h = px(12. + MENU_ROW * shown_items as f64);
        let w = px(MENU_WIDTH).min(column.width);
        let r = Rect { x: column.x, y: top - px(8.) - h, width: w, height: h };
        crate::app::card::small(r, 12., scale, t, p.marks);
        if menu.items.is_empty() {
            let words = if menu.files { "No file of the workspace has that name." } else if self.commands.is_none() { "Asking the agent for its commands…" } else { "The agent has no such command." };
            p.text(Rect { x: r.x + px(14.), y: r.y + px(6.), width: r.width - px(28.), height: px(MENU_ROW) }, words, Style::Entry, Align::Start, c.tertiary);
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
        Some((r, hits))
    }
}

/// A file's size, as people say it.
pub fn bytes(n: u64) -> String {
    match n {
        0..1000 => format!("{n} bytes"),
        1000..1_000_000 => format!("{} KB", n.div_ceil(1000)),
        _ => format!("{:.1} MB", n as f64 / 1e6),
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
    fn sizes_read_as_people_say_them() {
        assert_eq!(bytes(412_000), "412 KB");
        assert_eq!(bytes(1_500_000), "1.5 MB");
    }
}

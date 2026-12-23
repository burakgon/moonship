//! The card of a note under the lines it is on, as it is written and as it
//! is kept. A diff and a plan in a chat have the same ones, with the same
//! words and keys. Each says what it drew and what a press there does; what
//! comes of that is its page's.
use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    look, multiline,
    renderer::Align,
    sidebar::Rect,
    text_field,
    theme::Theme,
};

/// What the field of a note asks.
const ASKS: &str = "What should the agent know about this?";
/// How many rows of a long note are in sight.
const ROWS: usize = 6;
/// The room a note that is written takes beside its words, and the most and
/// the least its words take, in points.
const AROUND: f64 = 64.;
const WORDS: (f64, f64) = (20., 93.);
/// The widest a note is written, in points.
const WIDE: f64 = 560.;

/// What a press on a card does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// On a note that is written: its words, and what keeps it, leaves it
    /// and deletes it.
    Body,
    Save,
    Cancel,
    Delete,
    /// On a kept one: opens it to be changed, anywhere on it and by name.
    Open,
    Edit,
    Remove,
    Resolve,
    Unresolve,
    /// Unfolds a resolved one, and folds it again.
    Show,
    Hide,
}

impl Press {
    /// What its button says.
    fn word(self) -> &'static str {
        match self {
            Press::Body | Press::Save | Press::Open => "",
            Press::Cancel => "Cancel",
            Press::Edit => "Edit",
            Press::Delete | Press::Remove => "Delete",
            Press::Resolve => "Resolve",
            Press::Unresolve => "Unresolve",
            Press::Show => "Show",
            Press::Hide => "Hide",
        }
    }

    /// What the window's description calls it.
    pub fn name(self) -> &'static str {
        match self {
            Press::Body => "body",
            Press::Save => "save",
            Press::Cancel => "cancel",
            Press::Delete => "delete",
            Press::Open => "open",
            Press::Edit => "edit",
            Press::Remove => "remove",
            Press::Resolve => "resolve",
            Press::Unresolve => "unresolve",
            Press::Show => "show",
            Press::Hide => "hide",
        }
    }
}

/// A part of a card as it was drawn: what it is called, what a press on it
/// does, where it is, and its words.
#[derive(Clone, Debug)]
pub struct Part {
    pub name: &'static str,
    pub press: Option<Press>,
    pub rect: Rect,
    pub words: String,
}

/// What the card of a kept note lies on, and how far its rows stand apart:
/// between the lines of a diff, or in the text of a chat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Diff,
    Text,
}

impl Face {
    /// From one of its rows to the next, in points.
    fn step(self) -> f64 {
        match self {
            Face::Diff => 20.,
            Face::Text => 23.,
        }
    }

    /// Over its first row and under its last, and beside them.
    fn rim(self) -> (f64, f64) {
        match self {
            Face::Diff => (3., 12.),
            Face::Text => (7.5, 13.),
        }
    }

    /// How much of its gap is over the card, and under it.
    pub fn apart(self) -> (f64, f64) {
        match self {
            Face::Diff => (4., 4.),
            Face::Text => (6., 10.),
        }
    }

    /// How high the gap of `rows` rows is.
    fn high(self, rows: usize) -> f64 {
        rows as f64 * self.step() + 2. * self.rim().0 + self.apart().0 + self.apart().1
    }
}

/// How high the gap is of a kept note whose words have `room` points: with
/// a row more where there is one more thing to say of it, or folded to one.
pub fn kept_height(face: Face, body: &str, room: f64, more: bool, folded: bool) -> f64 {
    face.high(if folded { 1 } else { 1 + rows(body, room).len() + usize::from(more) })
}

/// How high the gap is of a note that is written, in `room` points.
pub fn written_height(body: &multiline::Editor, room: f64) -> f64 {
    let text = f64::from(body.height((room.min(WIDE) * 2.) as i32, 2.)) / 2.;
    text.clamp(WORDS.0, WORDS.1) + AROUND
}

/// Where the note that is written lies in its gap, from `left` pixels in and
/// so far from its end, and its words in it.
pub fn sheet(gap: Rect, left: i32, right: i32, scale: f64) -> (Rect, Rect) {
    let px = |n: f64| (n * scale).round() as i32;
    let width = (gap.width - left - right).min(px(WIDE)).max(px(120.));
    let sheet = Rect { x: gap.x + left, y: gap.y + px(6.), width, height: gap.height - px(12.) };
    (sheet, Rect { x: sheet.x + px(4.), y: sheet.y + px(2.), width: sheet.width - px(8.), height: sheet.height - px(42.) })
}

/// A note that is written.
pub struct Written<'a> {
    pub body: &'a multiline::Editor,
    /// The lines it is on, as "Line 4".
    pub lines: &'a str,
    /// Whether it is one that was kept before.
    pub kept: bool,
    pub problem: Option<&'a str>,
    pub over: Option<Press>,
    pub keys: bool,
}

/// Draws a note that is written, and says where its cursor is.
pub fn written(p: &mut Paint<'_, '_>, t: &Theme, (sheet, field): (Rect, Rect), note: &Written<'_>, parts: &mut Vec<Part>) -> Rect {
    look::surface(p, sheet, 8., t.plane(2), false, t);
    look::edge(p, sheet, 8., tint(t.accent(), 0x90));
    let caret = note.body.draw_focused(p, field, t, ASKS, note.keys);
    let typed = &note.body.field.value;
    parts.push(Part { name: Press::Body.name(), press: Some(Press::Body), rect: sheet, words: typed.clone() });
    let row = Rect { x: sheet.x + p.px(8.), y: sheet.y + sheet.height - p.px(34.), width: sheet.width - p.px(16.), height: p.px(26.) };
    let save = if note.kept { "Save Note" } else { "Add Note" };
    let ready = !typed.trim().is_empty();
    let width = look::button_wide(save, false, p.scale);
    let main = Rect { x: row.x + row.width - width, width, ..row };
    look::button(p, main, save, None, look::Kind::Main, look::State::hover(note.over == Some(Press::Save)).off(!ready), t);
    parts.push(Part { name: if ready { Press::Save.name() } else { "save-off" }, press: ready.then_some(Press::Save), rect: main, words: save.into() });
    let mut quiet = |p: &mut Paint<'_, '_>, press: Press, before: Rect| {
        let width = look::button_wide(press.word(), false, p.scale);
        let r = Rect { x: before.x - p.px(6.) - width, width, ..row };
        look::button(p, r, press.word(), None, look::Kind::Quiet, look::State::hover(note.over == Some(press)), t);
        parts.push(Part { name: press.name(), press: Some(press), rect: r, words: press.word().into() });
        r
    };
    let cancel = quiet(p, Press::Cancel, main);
    if note.kept {
        quiet(p, Press::Delete, cancel);
    }
    let words = note.problem.map_or_else(|| format!("{} · {} adds it", note.lines, look::COMMAND_RETURN_KEY), str::to_owned);
    let ink = if note.problem.is_some() { t.status_label("error") } else { t.chrome.tertiary };
    let room = cancel.x - p.px(8.) - row.x - if note.kept { p.px(80.) } else { 0 };
    p.text(Rect { width: room.max(0), ..row }, &words, Style::Message, Align::Start, ink);
    parts.push(Part { name: "note-lines", press: None, rect: row, words });
    caret
}

/// A note that is kept.
pub struct Kept<'a> {
    pub body: &'a str,
    /// The lines it is on, as "Line 4", and what became of it: "not sent".
    pub lines: &'a str,
    pub state: &'a str,
    /// What may be done with it, from the right.
    pub presses: &'a [Press],
    /// A resolved one, and whether it is folded to one line.
    pub resolved: bool,
    pub folded: bool,
    /// Its lines are not as they were.
    pub lost: bool,
    pub over: Option<Press>,
}

/// Where the card of a kept note lies in its gap, from `left` pixels in and
/// so far from its end.
pub fn kept_at(face: Face, gap: Rect, left: i32, right: i32, scale: f64) -> Rect {
    let px = |n: f64| (n * scale).round() as i32;
    let (over, under) = face.apart();
    let most = if face == Face::Diff { px(720.) } else { i32::MAX };
    Rect { x: gap.x + left, y: gap.y + px(over), width: (gap.width - left - right).min(most), height: gap.height - px(over + under) }
}

/// Draws a note that is kept.
pub fn kept(p: &mut Paint<'_, '_>, t: &Theme, face: Face, card: Rect, note: &Kept<'_>, parts: &mut Vec<Part>) {
    let chrome = t.chrome;
    let (rim, side) = face.rim();
    let (pad, top, step) = (p.px(side), p.px(rim), p.px(face.step()));
    let row = move |n: usize| Rect { x: card.x + pad, y: card.y + top + n as i32 * step, width: card.width - 2 * pad, height: step };
    let lines = format!("{}{}", note.lines[..1].to_lowercase(), &note.lines[1..]);
    // Its buttons, from the right; where the words before them end.
    let buttons = |p: &mut Paint<'_, '_>, parts: &mut Vec<Part>| {
        let head = row(0);
        // Between the words of two of them there is less room in a text.
        let (within, apart) = if face == Face::Diff { (16., 4.) } else { (12., 0.) };
        let mut x = card.x + card.width - if face == Face::Diff { p.px(6.) } else { pad - p.px(within / 2.) };
        for &press in note.presses {
            let width = (Style::Message.wide(press.word()) * p.scale).ceil() as i32 + 1 + p.px(within);
            let r = Rect { x: x - width, y: head.y + (head.height - p.px(20.)) / 2, width, height: p.px(20.) };
            let over = note.over == Some(press);
            if over {
                p.fill(r, 6., t.over());
            }
            let ink = match press {
                Press::Resolve | Press::Show => look::link_ink(t),
                _ if over && face == Face::Text => chrome.label,
                _ => chrome.secondary,
            };
            p.text(r, press.word(), Style::Message, Align::Center, ink);
            parts.push(Part { name: press.name(), press: Some(press), rect: r, words: press.word().into() });
            x = r.x - p.px(apart);
        }
        x
    };
    if note.folded {
        // Resolved: one line, and Show.
        p.fill(card, 8., tint(chrome.label, 0x08));
        let x = buttons(p, parts);
        p.sized(Rect { x: card.x + p.px(10.), y: card.y, width: p.px(13.), height: card.height }, Icon::Check, 12., chrome.tertiary);
        let said = format!("Resolved note on {lines} · {}", note.state);
        p.text(Rect { x: card.x + p.px(30.), y: card.y, width: x - card.x - p.px(36.), height: card.height }, &said, Style::Note, Align::Start, chrome.tertiary);
        return;
    }
    // A press on it opens it, where it can be changed: found after its
    // buttons, which are told after it.
    let opens = note.presses.contains(&Press::Edit) || note.presses.contains(&Press::Hide);
    let over = matches!(note.over, Some(Press::Open | Press::Edit));
    let quiet = match face {
        Face::Diff => {
            p.fill(card, 8., tint(t.accent(), if over { 0x22 } else { 0x14 }));
            look::edge(p, card, 8., tint(t.accent(), 0x50));
            chrome.tertiary
        }
        Face::Text => {
            p.fill(card, 11., tint(t.plane(2), 0xff));
            if over {
                p.fill(card, 11., tint(chrome.label, 0x08));
            }
            look::edge(p, card, 11., t.edge());
            chrome.secondary
        }
    };
    if opens {
        parts.push(Part { name: Press::Open.name(), press: Some(Press::Open), rect: card, words: String::new() });
    }
    let x = buttons(p, parts);
    let whose = if note.resolved { "Resolved note" } else { "Your note" };
    let head = row(0);
    p.text(Rect { width: x - head.x - p.px(8.), ..head }, &format!("{whose} · {lines} · {}", note.state), Style::Note, Align::Start, quiet);
    let words = rows(note.body, f64::from(card.width - 2 * pad) / p.scale);
    for (n, text) in words.iter().enumerate() {
        p.text(row(n + 1), &text_field::visible(text), Style::Message, Align::Start, chrome.label);
    }
    if note.lost {
        p.text(row(words.len() + 1), "Its lines have changed since it was written.", Style::Note, Align::Start, t.status_label("blocked"));
    }
}

/// A note's words in rows of `room` points, no more than `ROWS`.
fn rows(body: &str, room: f64) -> Vec<String> {
    let mut lines: Vec<String> = multiline::wrap(body, room.max(40.), |text| Style::Message.wide(text)).into_iter().map(|row| body[row].trim_end().to_owned()).collect();
    if lines.is_empty() {
        lines.push(String::new());
    }
    if lines.len() > ROWS {
        lines.truncate(ROWS);
        lines[ROWS - 1].push('…');
    }
    lines
}

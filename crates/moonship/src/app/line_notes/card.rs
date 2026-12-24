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

/// What the field of a note asks, and what a note says that takes no more.
const ASKS: &str = "What should the agent know about this?";
pub const TOO_LARGE: &str = "A note holds up to 16 KB.";
/// How many rows of a long note are in sight.
const ROWS: usize = 6;
/// The room a note that is written takes beside its words, and the most and
/// the least its words take, in points.
const AROUND: f64 = 64.;
const WORDS: (f64, f64) = (20., 93.);
/// The widest a note is written, in points.
pub const WIDE: f64 = 560.;
/// How far beside its card the row of its buttons begins, how far they stand
/// from each other and from the words beside them, and how high a row of
/// words over them is.
const FOOT: (f64, f64, f64, f64) = (8., 6., 8., 17.);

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

/// What stands under the words of a note that is written.
#[derive(Clone, Copy)]
pub struct Foot<'a> {
    /// The lines it is on, as "Line 4".
    pub lines: &'a str,
    /// Whether it is one that was kept before.
    pub kept: bool,
    pub problem: Option<&'a str>,
}

impl Foot<'_> {
    fn save(&self) -> &'static str {
        if self.kept { "Save Note" } else { "Add Note" }
    }

    fn adds(&self) -> String {
        format!("{} · {} adds it", self.lines, look::COMMAND_RETURN_KEY)
    }

    /// Whether one that was kept can be deleted here too, in a row `room`
    /// points wide: its own card has that as well.
    fn deletes(&self, room: f64) -> bool {
        self.kept && self.buttons(true) <= room
    }

    /// How wide its buttons are, in points, with Delete or without.
    fn buttons(&self, delete: bool) -> f64 {
        let wide = |words: &str| f64::from(look::button_wide(words, false, 2.)) / 2.;
        wide(self.save()) + FOOT.1 + wide(Press::Cancel.word()) + if delete { FOOT.1 + wide(Press::Delete.word()) } else { 0. }
    }

    /// Whether `words` go beside its buttons in a row `room` points wide.
    fn beside(&self, words: &str, room: f64) -> bool {
        Style::Message.wide(words) + 1. <= room - self.buttons(self.deletes(room)) - FOOT.2
    }

    /// The lines it is on and the key that adds it, or what is wrong with it,
    /// in rows over its buttons, where a card `wide` points wide has no room
    /// for that beside them: cut short it would not say what to do.
    fn rows(&self, wide: f64) -> Vec<String> {
        let room = wide - 2. * FOOT.0;
        let words = self.problem.map_or_else(|| self.adds(), str::to_owned);
        if self.beside(&words, room) {
            return Vec::new();
        }
        multiline::wrap(&words, room, |text| Style::Message.wide(text)).into_iter().map(|row| words[row].trim_end().to_owned()).collect()
    }
}

/// How high the gap is of a note that is written, whose words have `room`
/// points, with what stands under them.
pub fn written_height(body: &multiline::Editor, room: f64, foot: &Foot<'_>) -> f64 {
    let room = room.min(WIDE);
    let text = f64::from(body.height((room * 2.) as i32, 2.)) / 2.;
    text.clamp(WORDS.0, WORDS.1) + AROUND + FOOT.3 * foot.rows((room + 8.).min(WIDE)).len() as f64
}

/// Where the note that is written lies in its gap, from `left` pixels in and
/// so far from its end, and its words in it, over what stands under them.
pub fn sheet(gap: Rect, left: i32, right: i32, scale: f64, foot: &Foot<'_>) -> (Rect, Rect) {
    let px = |n: f64| (n * scale).round() as i32;
    let width = (gap.width - left - right).min(px(WIDE)).max(px(120.));
    let sheet = Rect { x: gap.x + left, y: gap.y + px(6.), width, height: gap.height - px(12.) };
    let under = 42. + FOOT.3 * foot.rows(f64::from(width) / scale).len() as f64;
    (sheet, Rect { x: sheet.x + px(4.), y: sheet.y + px(2.), width: sheet.width - px(8.), height: sheet.height - px(under) })
}

/// A note that is written.
pub struct Written<'a> {
    pub body: &'a multiline::Editor,
    pub foot: Foot<'a>,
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
    let row = Rect { x: sheet.x + p.px(FOOT.0), y: sheet.y + sheet.height - p.px(34.), width: sheet.width - p.px(2. * FOOT.0), height: p.px(26.) };
    let (foot, save) = (&note.foot, note.foot.save());
    let ready = !typed.trim().is_empty();
    let width = look::button_wide(save, false, p.scale);
    let main = Rect { x: row.x + row.width - width, width, ..row };
    look::button(p, main, save, None, look::Kind::Main, look::State::hover(note.over == Some(Press::Save)).off(!ready), t);
    parts.push(Part { name: if ready { Press::Save.name() } else { "save-off" }, press: ready.then_some(Press::Save), rect: main, words: save.into() });
    let mut quiet = |p: &mut Paint<'_, '_>, press: Press, before: Rect| {
        let width = look::button_wide(press.word(), false, p.scale);
        let r = Rect { x: before.x - p.px(FOOT.1) - width, width, ..row };
        look::button(p, r, press.word(), None, look::Kind::Quiet, look::State::hover(note.over == Some(press)), t);
        parts.push(Part { name: press.name(), press: Some(press), rect: r, words: press.word().into() });
        r
    };
    let mut last = quiet(p, Press::Cancel, main);
    let room = f64::from(row.width) / p.scale;
    if foot.deletes(room) {
        last = quiet(p, Press::Delete, last);
    }
    // Beside them its lines and the key, or what is wrong, on rows of its own
    // over them where that is longer; then the lines still, if they go there.
    let red = t.status_label("error");
    let ink = if foot.problem.is_some() { red } else { t.chrome.tertiary };
    let rows = foot.rows(f64::from(sheet.width) / p.scale);
    let step = p.px(FOOT.3);
    let over = Rect { y: row.y - rows.len() as i32 * step, height: rows.len() as i32 * step, ..row };
    for (n, words) in rows.iter().enumerate() {
        p.text(Rect { y: over.y + n as i32 * step, height: step, ..row }, words, Style::Message, Align::Start, ink);
    }
    let adds = foot.adds();
    let beside = Rect { width: (last.x - p.px(FOOT.2) - row.x).max(0), ..row };
    match foot.problem {
        Some(problem) if rows.is_empty() => {
            p.text(beside, problem, Style::Message, Align::Start, red);
            parts.push(Part { name: "wrong", press: None, rect: row, words: problem.to_owned() });
        }
        problem => {
            if let Some(problem) = problem {
                parts.push(Part { name: "wrong", press: None, rect: over, words: problem.to_owned() });
            }
            let fits = foot.beside(&adds, room);
            if fits {
                p.text(beside, &adds, Style::Message, Align::Start, t.chrome.tertiary);
            }
            if fits || problem.is_none() {
                parts.push(Part { name: "note-lines", press: None, rect: if fits { row } else { over }, words: adds });
            }
        }
    }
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
    let head = row(0);
    let head = Rect { width: x - head.x - p.px(8.), ..head };
    p.text(head, &said_of_kept(note, f64::from(head.width) / p.scale), Style::Note, Align::Start, quiet);
    let words = rows(note.body, f64::from(card.width - 2 * pad) / p.scale);
    for (n, text) in words.iter().enumerate() {
        p.text(row(n + 1), &text_field::visible(text), Style::Message, Align::Start, chrome.label);
    }
    if note.lost {
        p.text(row(words.len() + 1), "Its lines have changed since it was written.", Style::Note, Align::Start, t.status_label("blocked"));
    }
}

/// What the head of a kept note says in `room` points: whose it is, its lines
/// and what became of it. Where they have no room beside its buttons, what
/// became of it is the last to go: its place shows the lines.
fn said_of_kept(note: &Kept<'_>, room: f64) -> String {
    let upper = |words: &str| words.chars().take(1).flat_map(char::to_uppercase).chain(words.chars().skip(1)).collect::<String>();
    let whose = if note.resolved { "Resolved note" } else { "Your note" };
    let lines = format!("{}{}", note.lines[..1].to_lowercase(), &note.lines[1..]);
    let least = if note.resolved { "Resolved".to_owned() } else { upper(note.state) };
    let ways = [format!("{whose} · {lines} · {}", note.state), format!("{} · {}", note.lines, note.state)];
    ways.into_iter().find(|words| Style::Note.wide(words) <= room).unwrap_or(least)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{line_notes, renderer::Mark, theme};

    /// The head of a kept note loses no word half: with little room beside its
    /// buttons it says less, and what became of the note last of all.
    #[test]
    fn the_head_of_a_kept_note_says_less_where_there_is_little_room_and_is_never_cut() {
        for (state, resolved, ways) in [
            ("not sent", false, ["Your note · lines 120–124 · not sent", "Lines 120–124 · not sent", "Not sent"]),
            ("moved to the field", false, ["Your note · lines 120–124 · moved to the field", "Lines 120–124 · moved to the field", "Moved to the field"]),
            ("sent 09:41", true, ["Resolved note · lines 120–124 · sent 09:41", "Lines 120–124 · sent 09:41", "Resolved"]),
        ] {
            let note = Kept { body: "Only on timeouts.", lines: "Lines 120–124", state, presses: &[], resolved, folded: false, lost: false, over: None };
            for way in ways {
                let room = Style::Note.wide(way);
                assert_eq!(said_of_kept(&note, room), way);
                assert!(way == ways[2] || said_of_kept(&note, room - 1.) != way, "{way}");
            }
        }
    }

    /// A note that is written says whole which lines it is on and by which key
    /// it is added, or what is wrong with it and what to do: on a card of any
    /// width, under its words and never under its buttons, which are on the
    /// card. Where three have no room it is deleted from the card it has once
    /// it is kept.
    #[test]
    fn what_a_note_says_while_it_is_written_is_never_cut() {
        let adds = format!("Lines 120–124 · {} adds it", look::COMMAND_RETURN_KEY);
        for wide in [560., 420., 330., 290., 205.] {
            for kept in [false, true] {
                for problem in [None, Some(line_notes::TOO_LONG), Some(line_notes::UNREADABLE), Some(TOO_LARGE)] {
                    let body = multiline::Editor::new("Only on timeouts.".into());
                    let foot = Foot { lines: "Lines 120–124", kept, problem };
                    let height = written_height(&body, wide - 8., &foot);
                    let gap = Rect { x: 0, y: 0, width: (wide * 2.) as i32, height: (height * 2.) as i32 };
                    let (sheet, field) = sheet(gap, 0, 0, 2., &foot);
                    let (mut marks, mut parts) = (Vec::new(), Vec::new());
                    written(&mut Paint { marks: &mut marks, scale: 2. }, &theme::DARK, (sheet, field), &Written { body: &body, foot, over: None, keys: true }, &mut parts);
                    let ink = problem.map_or(theme::DARK.chrome.tertiary, |_| theme::DARK.status_label("error"));
                    // A label is told by where its letters stand.
                    let rows = marks.iter().filter_map(|mark| match mark {
                        Mark::Label { text, x, y, width, color, .. } if color[..3] == ink[..] => Some((text.trim().to_owned(), Rect { x: *x, y: *y - 22, width: i32::from(*width), height: 28 })),
                        _ => None,
                    });
                    let rows: Vec<(String, Rect)> = rows.filter(|(text, _)| text != ASKS).collect();
                    let said = rows.iter().map(|(text, _)| text.as_str()).collect::<Vec<_>>().join(" ");
                    let case = format!("{wide} {kept} {problem:?}: {rows:?}");
                    assert_eq!(said, problem.unwrap_or(&adds), "{case}");
                    let buttons: Vec<Rect> = parts.iter().filter(|part| part.name != Press::Body.name() && (part.press.is_some() || part.name == "save-off")).map(|part| part.rect).collect();
                    assert_eq!(buttons.len(), if kept && wide > 250. { 3 } else { 2 }, "{case}");
                    assert!(buttons.iter().all(|b| b.x >= sheet.x && b.x + b.width <= sheet.x + sheet.width), "{case} {buttons:?} {sheet:?}");
                    for (text, r) in &rows {
                        assert!(Style::Message.wide(text) * 2. <= f64::from(r.width) + 1., "{case}");
                        assert!(r.y >= field.y + field.height && r.y + r.height <= sheet.y + sheet.height, "{case} {field:?} {sheet:?}");
                        let end = r.x + (Style::Message.wide(text) * 2.) as i32;
                        assert!(buttons.iter().all(|b| end <= b.x || r.y + r.height <= b.y), "{case} {buttons:?}");
                    }
                    assert!(field.height >= (WORDS.0 * 2.) as i32, "its words keep their room: {case}");
                }
            }
        }
    }
}

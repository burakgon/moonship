//! The two controls of the notes in the head of a file or a diff (0.31):
//! "Notes 3", which lists them, and "Send 3 Notes to Claude Code", the
//! head's one blue, whose chevron offers another agent, a new chat, or the
//! notes as text. Neither shows while there are no notes; Send shows while
//! some wait to be sent.
use crate::app::{
    card::Paint,
    look::{self, Kind, State},
    sidebar::Rect,
    theme::Theme,
};

/// What the head says of the notes, as the window counts them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    /// Notes not resolved, sent or not.
    pub unresolved: usize,
    /// Of those, the ones not sent yet: what Send gives.
    pub waiting: usize,
    pub resolved: usize,
    /// The agent Send gives them to: the one of the workspace looked at
    /// last; none where no agent runs there.
    pub agent: Option<String>,
    /// Changes wait for the store's lock for some seconds (0.31).
    pub saving: bool,
}

impl Shown {
    /// What the stores at these places hold together, for no agent yet.
    pub fn of<'a>(places: impl IntoIterator<Item = &'a std::path::Path>) -> Shown {
        let mut shown = Shown::default();
        for place in places {
            super::look(place, |book| {
                let unresolved = book.unresolved();
                shown.unresolved += unresolved;
                shown.waiting += book.notes.iter().filter(|note| note.open()).count();
                shown.resolved += book.notes.len() - unresolved;
            });
            shown.saving |= super::saving(place);
        }
        shown
    }
}

/// A press on one of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// The list, under its button.
    List(Rect),
    /// Send, to the agent named.
    Send,
    /// The chevron of Send, under it.
    More(Rect),
}

/// Which of them, for the pointer and the hits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    List,
    Send,
    More,
    /// "Notes are being saved…": words, no press.
    Saving,
}

/// "Notes (3)", or "Notes" where all are resolved: what the list says
/// of them at its top.
pub fn list_words(shown: &Shown) -> String {
    if shown.unresolved == 0 { "Notes".into() } else { format!("Notes ({})", shown.unresolved) }
}

/// What the list's button says: "Notes 3", its count in a pill; "Notes"
/// where all are resolved.
pub fn list_label(shown: &Shown) -> String {
    if shown.unresolved == 0 { "Notes".into() } else { format!("Notes {}", shown.unresolved) }
}

/// The words of the list's button and its count, as `list_label` gave
/// them.
pub fn list_parts(label: &str) -> (&str, usize) {
    label.rsplit_once(' ').and_then(|(words, count)| Some((words, count.parse().ok()?))).unwrap_or((label, 0))
}

/// "Send 3 Notes to Claude Code", shorter where there is less room.
pub fn send_words(shown: &Shown, short: bool) -> String {
    let count = if shown.waiting == 1 { "1 Note".to_owned() } else { format!("{} Notes", shown.waiting) };
    match (&shown.agent, short) {
        (Some(agent), false) => format!("Send {count} to {agent}"),
        (None, false) => format!("Send {count} to…"),
        (_, true) => format!("Send {count}"),
    }
}

/// Where they lie, ending at `end` with their middle at `mid`: each part
/// and its rect, and where they begin; none where there are no notes. In
/// `easy` pixels they say all they have to. In `most` at the most Send does
/// without its agent's name, then the list gives way, and Send last: what
/// is not in the head is in its "…".
pub fn lay_out(shown: &Shown, end: i32, mid: i32, (easy, most): (i32, i32), scale: f64) -> (Vec<(Part, Rect, String)>, i32) {
    let px = |n: f64| (n * scale).round() as i32;
    let any = shown.unresolved + shown.resolved > 0;
    let high = px(24.);
    let list_wide = look::select_counted_wide("Notes", shown.unresolved, scale);
    let more = px(26.);
    let send_wide = |words: &str| look::button_wide(words, false, scale) + more;
    let gap = px(8.);
    let need = |list: bool, send: Option<&str>| {
        let (list, send) = (if list { list_wide } else { 0 }, send.map_or(0, send_wide));
        list + send + if list > 0 && send > 0 { gap } else { 0 }
    };
    let (long, short) = (send_words(shown, false), send_words(shown, true));
    let ways = match shown.waiting {
        0 => vec![(any, None, most)],
        _ => vec![(any, Some(&*long), easy), (any, Some(&*short), most), (false, Some(&*short), most)],
    };
    let (list, send) = ways.into_iter().find(|&(list, send, room)| need(list, send) <= room).map_or((false, None), |(list, send, _)| (list, send));
    let mut parts = Vec::new();
    let mut x = end;
    if let Some(words) = send {
        let wide = send_wide(words);
        let r = Rect { x: x - wide, y: mid - high / 2, width: wide, height: high };
        parts.push((Part::Send, Rect { width: wide - more, ..r }, words.to_owned()));
        parts.push((Part::More, Rect { x: r.x + wide - more, width: more, ..r }, String::new()));
        x = r.x - gap;
    }
    // Where the last of them begins: the list goes a gap before Send.
    let mut start = if send.is_some() { x + gap } else { x };
    if list {
        let r = Rect { x: x - list_wide, y: mid - high / 2, width: list_wide, height: high };
        parts.push((Part::List, r, list_label(shown)));
        start = r.x;
    }
    if shown.saving {
        let wide = (crate::app::glyphs::Style::Note.wide(super::SAVING) * scale).ceil() as i32;
        if start - gap - wide >= end - easy {
            let r = Rect { x: start - gap - wide, y: mid - high / 2, width: wide, height: high };
            parts.push((Part::Saving, r, super::SAVING.to_owned()));
            start = r.x;
        }
    }
    (parts, start)
}

/// Draws them as `lay_out` placed them.
pub fn draw(p: &mut Paint<'_, '_>, parts: &[(Part, Rect, String)], hover: Option<Part>, theme: &Theme) {
    let send = parts.iter().find(|(part, ..)| *part == Part::Send);
    let more = parts.iter().find(|(part, ..)| *part == Part::More);
    if let (Some((_, main, words)), Some((_, chevron, _))) = (send, more) {
        let whole = Rect { width: main.width + chevron.width, ..*main };
        let state = State::hover(matches!(hover, Some(Part::Send | Part::More)));
        look::split(p, whole, chevron.width, words, Kind::Main, state, theme);
    }
    if let Some((_, r, words)) = parts.iter().find(|(part, ..)| *part == Part::List) {
        let (words, count) = list_parts(words);
        look::select_counted(p, *r, words, count, State::hover(hover == Some(Part::List)), theme);
    }
    if let Some((_, r, words)) = parts.iter().find(|(part, ..)| *part == Part::Saving) {
        p.text(*r, words, crate::app::glyphs::Style::Note, crate::app::renderer::Align::End, theme.chrome.tertiary);
    }
}

/// The lines of the seam's description: `notes-head list RECT Notes 3`.
pub fn describe(parts: &[(Part, Rect, String)], out: &mut String) {
    use std::fmt::Write as _;
    for (part, r, words) in parts {
        let name = match part {
            Part::List => "list",
            Part::Send => "send",
            Part::More => "more",
            Part::Saving => "saving",
        };
        let _ = writeln!(out, "notes-head {name} {r} {words}");
    }
}

/// The press a part gives.
pub fn press(part: Part, r: Rect) -> Press {
    match part {
        Part::List => Press::List(r),
        Part::Send => Press::Send,
        Part::More | Part::Saving => Press::More(r),
    }
}

/// The caption of the list: "Notes (3) · not sent yet".
pub fn caption(shown: &Shown) -> String {
    let sent = shown.unresolved - shown.waiting.min(shown.unresolved);
    let state = match (shown.waiting, sent) {
        (0, 0) => return format!("{} · all resolved", list_words(shown)),
        (_, 0) => "not sent yet".to_owned(),
        (0, _) => "all sent".to_owned(),
        (waiting, _) => format!("{waiting} not sent yet"),
    };
    format!("{} · {state}", list_words(shown))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parts laid out in this room, by what they are and say.
    fn laid(shown: &Shown, room: (i32, i32)) -> Vec<(Part, String)> {
        let (parts, start) = lay_out(shown, 1000, 20, room, 2.);
        for (part, r, _) in &parts {
            assert!(r.x >= start && r.x + r.width <= 1000 && 1000 - start <= room.0.max(room.1), "{part:?} {r:?} {start}");
        }
        assert_eq!(start, parts.iter().map(|(_, r, _)| r.x).min().unwrap_or(1000));
        parts.into_iter().map(|(part, _, words)| (part, words)).collect()
    }

    #[test]
    fn in_a_narrower_head_send_says_less_then_the_list_goes_and_send_last() {
        let shown = Shown { unresolved: 3, waiting: 2, agent: Some("Claude Code".into()), ..Shown::default() };
        let named = (Part::Send, "Send 2 Notes to Claude Code".to_owned());
        let short = (Part::Send, "Send 2 Notes".to_owned());
        let (more, list) = ((Part::More, String::new()), (Part::List, "Notes 3".to_owned()));
        assert_eq!(laid(&shown, (900, 900)), [named, more.clone(), list.clone()]);
        // The agent's name takes no room from what stands before it.
        assert_eq!(laid(&shown, (500, 900)), [short.clone(), more.clone(), list.clone()]);
        assert_eq!(laid(&shown, (0, 300)), [short, more]);
        assert!(laid(&shown, (0, 200)).is_empty());
        // With none to send, the list alone; with none at all, nothing.
        let sent = Shown { waiting: 0, ..shown };
        assert_eq!(laid(&sent, (0, 260)), [list]);
        assert!(laid(&sent, (0, 100)).is_empty());
        assert!(laid(&Shown::default(), (900, 900)).is_empty());
    }
}

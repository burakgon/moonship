//! A conversation to go on with as one line: the mark of its agent, what it
//! is called and when it was used last. Under the card of new work, and since
//! 0.55 under the field of a chat in which nothing was said yet.
use crate::app::{
    card::Paint,
    conversations::Conversation,
    glyphs::Style,
    icons::Icon,
    menus::Command,
    renderer::Align,
    sidebar::{Bar, Rect},
    text_field::visible,
    theme::Theme,
};

/// What parts them from the card, their heading, and each one's row.
pub const GAP: f64 = 18.;
pub const HEAD: f64 = 24.;
pub const ROW: f64 = 34.;
/// How round a row is.
pub const ROUND: f64 = 9.;
pub const SAYS: &str = "Recent";

/// What the heading's link says, with the keys of Resume a Conversation.
pub fn all() -> String {
    crate::app::shortcuts::hint("All Conversations", Command::ResumeConversation).replace(['(', ')'], "")
}

/// When a conversation was last used, as the Resume card says it, after the
/// account that keeps it where that is another one than `own`, a profile.
pub fn when(bar: &Bar, conversation: &Conversation, now: u64, own: Option<&str>) -> String {
    let age = match (conversation.terminal, conversation.elsewhere()) {
        (Some(_), _) => "Open".to_owned(),
        (None, true) => "Running".to_owned(),
        (None, false) => crate::app::shipping::age(now, conversation.used / 1000),
    };
    // Without a profile it is kept in its agent's usual home.
    let kept = if conversation.profile.is_empty() { own.map(|_| conversation.agent.as_str()) } else { Some(conversation.profile.as_str()) };
    let profile = kept.filter(|kept| own != Some(*kept)).and_then(|kept| bar.projects.profiles.iter().flatten().find(|profile| profile.id == kept || conversation.profile.is_empty() && profile.home.is_empty() && profile.agent.chat_name() == kept));
    match profile.filter(|profile| own != Some(profile.id.as_str())).map(|profile| if profile.name.is_empty() { profile.title.as_str() } else { profile.name.as_str() }) {
        Some(account) => format!("{account} · {age}"),
        None => age,
    }
}

/// Draws one in `r`, `when` at its end.
pub fn row(p: &mut Paint<'_, '_>, theme: &Theme, r: Rect, conversation: &Conversation, when: &str, lit: bool) {
    let c = &theme.chrome;
    if lit {
        p.fill(r, ROUND, theme.over());
    }
    let right = r.x + r.width - p.px(4.);
    p.sized(Rect { x: r.x + p.px(4.), width: p.px(16.), ..r }, Icon::agent(&conversation.agent), 15., c.secondary);
    let width = p.px(Style::Entry.wide(when)) + 2;
    p.text(Rect { x: right - width, width, ..r }, when, Style::Entry, Align::End, c.secondary);
    let x = r.x + p.px(4. + 16. + 11.);
    p.text(Rect { x, width: right - width - p.px(12.) - x, ..r }, &visible(&conversation.title), Style::Quiet, Align::Start, c.label);
}

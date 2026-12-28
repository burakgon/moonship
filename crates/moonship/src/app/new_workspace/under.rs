//! What stands under the card: the conversations to go on with where the
//! work goes. Beside a new project the two ways to one that is there
//! already; and while nothing is chosen the folders the agents of this
//! computer have worked in, or on a computer that has none the three ways to
//! begin.
use super::*;
use crate::app::{
    conversations::Conversation,
    look as the,
    menus::Command,
    new_work::{
        Do, Kind, On, above,
        find::{Within, open_key},
        leaf,
        told::Found,
        world::{World, amid},
    },
    page::cut,
    theme::scale as size,
};

/// The conversations: what parts them from the card, their heading, and
/// each one's row; three at most, and four of what was found.
const GAP: f64 = 18.;
const HEAD: f64 = 24.;
const ROW: f64 = 34.;
const RECENT_MOST: usize = 3;
const FOUND_MOST: usize = 4;
/// The line of the two ways beside a new project.
const HAVE_GAP: f64 = 20.;
const HAVE: f64 = 24.;
const LINK_PAD: f64 = 7.;
/// A row's tile, and how round a row and a tile are.
const TILE: f64 = 20.;
const ROUND: f64 = 9.;
const TILE_ROUND: f64 = 6.;

/// What the heading's link says, with the keys of Resume a Conversation.
pub(super) fn all() -> String {
    crate::app::shortcuts::hint("All Conversations", Command::ResumeConversation).replace(['(', ')'], "")
}

/// How long ago an agent last worked somewhere, as a person says it.
pub(super) fn ago(now: u64, then: u64) -> String {
    let day = |seconds: u64| (i64::try_from(seconds).unwrap_or(0) + crate::app::new_tab::offset()).div_euclid(86_400);
    match day(now) - day(then) {
        ..=0 => "today".into(),
        1 => "yesterday".into(),
        days @ 2..=6 => format!("{days} days ago"),
        7..=13 => "last week".into(),
        days @ 14..=30 => format!("{} weeks ago", days / 7),
        31..=60 => "last month".into(),
        days => format!("{} months ago", days / 30),
    }
}

/// A row that leads somewhere, or one of the two ways.
#[derive(Clone, Debug)]
struct Line {
    does: Do,
    icon: Option<Icon>,
    tile: Option<(String, usize)>,
    name: String,
    more: String,
    end: String,
}

enum What {
    Recent(Vec<Conversation>),
    Lines(&'static str, &'static str, Vec<Line>),
    Have(Vec<Line>),
}

/// Where each of it is, in pixels.
pub(super) struct Under {
    heading: Option<(Rect, &'static str)>,
    aside: Option<(Rect, String)>,
    rows: Vec<Rect>,
    what: What,
}

impl What {
    fn count(&self) -> usize {
        match self {
            What::Recent(rows) => rows.len(),
            What::Lines(_, _, lines) | What::Have(lines) => lines.len(),
        }
    }
}

impl NewWorkspace {
    /// One was deleted: the page offers it no more.
    pub fn conversation_gone(&mut self, computer: &Connection, conversation: &Conversation) {
        self.recent.leave_out(computer, conversation);
    }

    /// The conversations of the folders the work goes to, on their computer,
    /// the newest first: three at most.
    pub(super) fn recent(&self, world: &World<'_>) -> Vec<Conversation> {
        let bar = world.bar(&self.aim.at);
        let (folders, whole): (Vec<String>, bool) = match (self.aim.kind, &self.aim.on, &self.source) {
            // Of a general folder only what was said right in it: all else is
            // somewhere under one's home.
            (Kind::NoProject, ..) => (self.aim.stands_in(world).into_iter().collect(), false),
            (Kind::Existing, On::Project(_), Some(source)) => {
                let mut folders: Vec<String> = bar.projects.saved().filter(|ws| ws.root == source.root).flat_map(|ws| bar.projects.held_in(ws)).map(str::to_owned).collect();
                folders.push(source.root.clone());
                (folders, true)
            }
            (Kind::Existing, On::Folder(folder), _) => (vec![folder.clone()], true),
            _ => return vec![],
        };
        let here = |folder: &str| folders.iter().any(|here| folder == here || whole && folder.strip_prefix(here.as_str()).is_some_and(|rest| rest.starts_with('/')));
        let mut rows: Vec<&Conversation> = self.recent.rows.iter().filter(|c| here(&c.folder)).collect();
        rows.sort_by_key(|c| std::cmp::Reverse(c.used));
        rows.truncate(RECENT_MOST);
        rows.into_iter().cloned().collect()
    }

    fn what(&self, world: &World<'_>, room: Room) -> What {
        let first = &world.0[0];
        let there = world.find(&self.aim.at).unwrap_or(first);
        let line = |does: Do, icon: Icon, name: &str, more: String, end: String| Line { does, icon: Some(icon), tile: None, name: name.into(), more, end };
        if self.aim.turn.is_some() {
            return What::Lines("", "", vec![]);
        }
        if !room.whole {
            return What::Recent(self.recent(world));
        }
        // The folder is opened on the computer that is chosen.
        let open = || Do::OpenFolder(self.aim.at.clone());
        let key = || if self.aim.at == "local" { open_key() } else { String::new() };
        match (self.aim.kind, &self.aim.on) {
            (Kind::New, _) => What::Have(vec![
                line(open(), Icon::Folder, "Open Folder…", String::new(), key()),
                line(Do::Open(Within::Repositories), Icon::Bring, "Clone Repository…", String::new(), String::new()),
            ]),
            (Kind::Existing, On::Nothing) => {
                let mut found: Vec<&Found> = first.folders().filter(|found| !found.agents.is_empty()).collect();
                found.sort_by_key(|found| std::cmp::Reverse(found.last));
                if found.is_empty() {
                    return What::Lines(
                        "Begin with",
                        "",
                        vec![
                            line(Do::Kind(Kind::New), Icon::Plus, "New Project…", if there.places().is_none_or(|places| places.git) { "An empty folder, with Git".into() } else { "An empty folder".into() }, String::new()),
                            line(open(), Icon::Folder, "Open Folder…", format!("Any folder on {}, with or without Git", amid(&there.called)), key()),
                            line(Do::Open(Within::Repositories), Icon::Bring, "Clone Repository…", "From your GitHub or any address".into(), String::new()),
                        ],
                    );
                }
                let now = crate::app::new_tab::now();
                let one = |found: &&Found| {
                    let name = leaf(&found.folder).to_owned();
                    let who = found.agents.first().map(|agent| title(agent)).unwrap_or_default();
                    let end = if found.last == 0 { who.to_owned() } else { format!("{who}, {}", ago(now, found.last)) };
                    Line { does: Do::Folder(first.name.to_owned(), found.folder.clone()), icon: None, tile: Some(first.bar.tile(&found.folder, &name)), name, more: first.short(above(&found.folder)), end }
                };
                What::Lines(FOUND, "Where your agents have worked", found.iter().take(FOUND_MOST).map(one).collect())
            }
            _ => What::Recent(self.recent(world)),
        }
    }

    /// How high it is with as many rows as are given, in points; and how
    /// many it would have.
    pub(super) fn under_high(&self, world: &World<'_>, room: Room) -> (usize, impl Fn(usize) -> f64 + use<>) {
        let what = self.what(world, room);
        let have = matches!(what, What::Have(_));
        let count = if have { usize::from(what.count() > 0) } else { what.count() };
        (count, move |n: usize| if n == 0 { 0. } else if have { HAVE_GAP + HAVE } else { GAP + HEAD + n as f64 * ROW })
    }

    /// Lays it out under `foot`, with as many rows as have room.
    pub(super) fn lay_under(&self, world: &World<'_>, room: Room, column: Rect, foot: i32, shown: usize) -> Option<Under> {
        let px = |n: f64| (n * room.scale).round() as i32;
        let wide = |style: Style, words: &str| (style.wide(words) * room.scale).ceil() as i32 + 1;
        if shown == 0 {
            return None;
        }
        let mut what = self.what(world, room);
        if let What::Have(lines) = &what {
            let y = foot + px(HAVE_GAP);
            let says = Rect { x: column.x + px(4.), y, width: wide(Style::Entry, HAVE_SAYS), height: px(HAVE) };
            let mut x = says.x + says.width + px(4.);
            let mut rows = Vec::new();
            for line in lines {
                let end = if line.end.is_empty() { 0 } else { px(LINK_PAD) + wide(Style::Message, &line.end) };
                let r = Rect { x, y, width: wide(Style::Tab, &line.name) + end + px(2. * LINK_PAD), height: px(HAVE) };
                // One without room for all of it has a line of its own.
                let r = if r.x + r.width > column.x + column.width { Rect { x: column.x, y: r.y + r.height, ..r } } else { r };
                x = r.x + r.width + px(4.);
                rows.push(r);
            }
            return Some(Under { heading: Some((says, HAVE_SAYS)), aside: None, rows, what });
        }
        match &mut what {
            What::Recent(rows) => rows.truncate(shown),
            What::Lines(_, _, lines) => lines.truncate(shown),
            What::Have(_) => {}
        }
        let heading = Rect { x: column.x + px(4.), y: foot + px(GAP), width: column.width - px(8.), height: px(HEAD) };
        let (says, aside) = match &what {
            What::Recent(_) => ("Recent", all()),
            What::Lines(says, aside, _) => (*says, (*aside).to_owned()),
            What::Have(_) => ("", String::new()),
        };
        let aside_wide = wide(if matches!(what, What::Recent(_)) { Style::Tab } else { Style::Note }, &aside);
        // The heading stays whole, and what is beside it only where it has
        // room.
        let aside = (!aside.is_empty() && aside_wide + wide(Style::Tab, says) + px(12.) <= heading.width).then(|| (Rect { x: heading.x + heading.width - aside_wide, width: aside_wide, ..heading }, aside));
        let rows = (0..what.count()).map(|n| Rect { x: column.x, y: heading.y + px(HEAD + ROW * n as f64), width: column.width, height: px(ROW) }).collect();
        Some(Under { heading: Some((heading, says)), aside, rows, what })
    }

    /// The part of it at a pixel.
    pub(super) fn at_under(under: &Under, x: f64, y: f64) -> Option<Part> {
        let recent = matches!(under.what, What::Recent(_));
        if recent && under.aside.as_ref().is_some_and(|(r, _)| r.contains(x, y)) {
            return Some(Part::All);
        }
        let at = under.rows.iter().position(|row| row.contains(x, y))?;
        Some(if recent { Part::Resume(at) } else { Part::Under(at) })
    }

    pub(super) fn draw_under(&self, p: &mut Paint<'_, '_>, world: &World<'_>, theme: &Theme, under: &Under, keys: bool) {
        let c = &theme.chrome;
        let now = crate::app::new_tab::now();
        if let What::Have(lines) = &under.what {
            if let Some((r, says)) = under.heading {
                p.text(r, says, Style::Entry, Align::Start, c.tertiary);
            }
            for (n, (r, line)) in under.rows.iter().zip(lines).enumerate() {
                let lit = the::lit(*r, self.hover == Some(Part::Under(n)));
                if lit {
                    p.fill(*r, size::HIGHLIGHT, theme.over());
                }
                if keys && self.focus == Part::Under(n) {
                    the::ring(p, *r, size::HIGHLIGHT, theme);
                }
                p.text(Rect { x: r.x + p.px(LINK_PAD), width: r.width - p.px(LINK_PAD), ..*r }, &line.name, Style::Tab, Align::Start, if lit { c.label } else { c.secondary });
                if !line.end.is_empty() {
                    p.text(Rect { width: r.width - p.px(LINK_PAD), ..*r }, &line.end, Style::Message, Align::End, c.tertiary);
                }
            }
            return;
        }
        if let Some((r, says)) = under.heading {
            p.text(r, says, Style::Tab, Align::Start, c.secondary);
        }
        if let Some((r, says)) = &under.aside {
            let (style, ink) = if matches!(under.what, What::Recent(_)) { (Style::Tab, if self.hover == Some(Part::All) { c.label } else { c.secondary }) } else { (Style::Note, c.tertiary) };
            p.text(*r, says, style, Align::End, ink);
        }
        for (n, r) in under.rows.iter().enumerate() {
            let part = if matches!(under.what, What::Recent(_)) { Part::Resume(n) } else { Part::Under(n) };
            if self.hover == Some(part) {
                p.fill(*r, ROUND, theme.over());
            }
            if keys && self.focus == part {
                the::ring(p, *r, ROUND, theme);
            }
            let right = r.x + r.width - p.px(4.);
            let end = |p: &mut Paint<'_, '_>, words: &str, style: Style| {
                let width = p.px(style.wide(words)) + 2;
                p.text(Rect { x: right - width, width, ..*r }, words, style, Align::End, c.secondary);
                right - width - p.px(12.)
            };
            match &under.what {
                What::Recent(rows) => {
                    let Some(conversation) = rows.get(n) else { continue };
                    p.sized(Rect { x: r.x + p.px(4.), width: p.px(16.), ..*r }, Icon::agent(&conversation.agent), 15., c.secondary);
                    let to = end(p, &when(world.bar(&self.aim.at), conversation, now), Style::Entry);
                    let x = r.x + p.px(4. + 16. + 11.);
                    p.text(Rect { x, width: to - x, ..*r }, &visible(&conversation.title), Style::Quiet, Align::Start, c.label);
                }
                What::Lines(_, _, lines) => {
                    let Some(line) = lines.get(n) else { continue };
                    let mut x = r.x + p.px(4.);
                    let sign = Rect { x, y: r.y + (r.height - p.px(TILE)) / 2, width: p.px(TILE), height: p.px(TILE) };
                    if let Some(icon) = line.icon {
                        p.sized(sign, icon, 16., c.secondary);
                    }
                    if let Some((letters, hue)) = &line.tile {
                        let (ink, ground) = theme.hue(*hue);
                        p.fill(sign, TILE_ROUND, ground);
                        p.text(sign, letters, Style::Chip, Align::Center, ink);
                    }
                    x += p.px(TILE + 9.);
                    let to = if line.end.is_empty() { right } else { end(p, &line.end, Style::Entry) };
                    let name = cut(Style::Cell, &visible(&line.name), to - x, p.scale);
                    let width = p.px(Style::Cell.wide(&name)) + 1;
                    p.text(Rect { x, width, ..*r }, &name, Style::Cell, Align::Start, c.label);
                    x += width + p.px(9.);
                    if to - x > p.px(40.) {
                        p.text(Rect { x, width: to - x, ..*r }, &cut(Style::Entry, &line.more, to - x, p.scale), Style::Entry, Align::Start, c.tertiary);
                    }
                }
                What::Have(_) => {}
            }
        }
    }

    pub(super) fn describe_under(&self, out: &mut String, world: &World<'_>, under: &Under) {
        let focus = |part: Part| if self.focus == part { " focus" } else { "" };
        let now = crate::app::new_tab::now();
        match &under.what {
            What::Recent(rows) => {
                if let Some((r, says)) = under.heading {
                    let _ = writeln!(out, "new-recent-heading page {r} {says}");
                }
                if let Some((r, says)) = &under.aside {
                    let _ = writeln!(out, "new-recent-all page {r} {says}");
                }
                for (n, (row, conversation)) in under.rows.iter().zip(rows).enumerate() {
                    let _ = writeln!(out, "new-recent {n} {row} {} | {} | {}", conversation.agent, visible(&conversation.title), when(world.bar(&self.aim.at), conversation, now));
                    // The one under the pointer is lit: a press resumes it.
                    if self.hover == Some(Part::Resume(n)) {
                        let _ = writeln!(out, "new-recent-lit {n} {row}");
                    }
                }
            }
            What::Lines(_, _, lines) | What::Have(lines) => {
                if let Some((r, says)) = under.heading {
                    let _ = writeln!(out, "new-under-heading page {r} {says}{}", under.aside.as_ref().map(|(_, aside)| format!(" | {aside}")).unwrap_or_default());
                }
                for (n, (r, line)) in under.rows.iter().zip(lines).enumerate() {
                    let more = [&line.more, &line.end].into_iter().filter(|word| !word.is_empty()).map(|word| format!(" | {word}")).collect::<String>();
                    let _ = writeln!(out, "new-under {n} {r}{} {}{more}", focus(Part::Under(n)), visible(&line.name));
                }
            }
        }
    }

    /// What a press on one of its rows leads to.
    pub(super) fn under_does(&self, world: &World<'_>, room: Room, at: usize) -> Option<Do> {
        match self.what(world, room) {
            What::Lines(_, _, lines) | What::Have(lines) => lines.into_iter().nth(at).map(|line| line.does),
            What::Recent(_) => None,
        }
    }

}

impl Under {
    /// The rows the keys can go to: the conversations are for the pointer,
    /// as ever.
    pub(super) fn stops(&self) -> impl Iterator<Item = Part> + use<> {
        (0..if matches!(self.what, What::Recent(_)) { 0 } else { self.rows.len() }).map(Part::Under)
    }

    /// How many rows had room.
    #[cfg(test)]
    pub(super) fn shown(&self) -> usize {
        self.rows.len()
    }
}

const HAVE_SAYS: &str = "Have it already?";
const FOUND: &str = if cfg!(target_os = "macos") { "Found on This Mac" } else { "Found on This Computer" };

/// When a conversation was last used, as the Resume card says it, after
/// the account that keeps it where another one does.
fn when(bar: &Bar, conversation: &Conversation, now: u64) -> String {
    let age = match (conversation.terminal, conversation.elsewhere()) {
        (Some(_), _) => "Open".to_owned(),
        (None, true) => "Running".to_owned(),
        (None, false) => crate::app::shipping::age(now, conversation.used / 1000),
    };
    let profile = bar.projects.profiles.iter().flatten().find(|profile| !conversation.profile.is_empty() && profile.id == conversation.profile);
    match profile.map(|profile| if profile.name.is_empty() { profile.title.as_str() } else { profile.name.as_str() }) {
        Some(account) => format!("{account} · {age}"),
        None => age,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_long_ago_an_agent_worked_somewhere_is_said_as_a_person_says_it() {
        let day = 86_400;
        let now = 1_800_000_000;
        assert_eq!([0, 1, 3, 8, 16, 40, 100].map(|days| ago(now, now - days * day)), ["today", "yesterday", "3 days ago", "last week", "2 weeks ago", "last month", "3 months ago"]);
        assert_eq!(ago(now, now + 60), "today");
    }
}

//! What stands over the card, the same whatever a start is for: the switch
//! of its three kinds, and three lines beside a tile. What it is in, large;
//! where that is, its computer and its folder; and the one sentence there is
//! to say, with what one can do besides. The room of all three is always
//! kept, so that nothing under them moves: only a sentence with no room on
//! its line takes another.
use super::*;
use crate::app::{
    look::{self as the, State},
    new_work::{
        Do, Kind, On,
        says::{Says, Who},
        world::World,
    },
    page::cut,
    theme::scale as size,
};

/// The switch: how high it is, what is kept inside its edge and beside each
/// of its words, that where it is narrow, and what parts it from the lines.
const SWITCH: f64 = 30.;
const INSIDE: f64 = 3.;
const AIR: f64 = 13.;
const AIR_NARROW: f64 = 7.;
const SWITCH_GAP: f64 = 18.;
/// The tile, how far from the first line's top it is, and what it shows.
const TILE: f64 = 44.;
const TILE_ROUND: f64 = 12.5;
const TILE_DOWN: f64 = 6.;
const SIGN: f64 = 20.;
/// Where the lines begin beside it, what a button of the first has on both
/// its sides and before its arrow, and how high it is; how wide the field of
/// a name is at the least and the most.
const TEXT: f64 = 54.;
const PAD: f64 = 9.;
const ARROW: f64 = 12.;
const NAME: f64 = 34.;
const FIELD: (f64, f64) = (300., 596.);
/// The second line and the third: how high each is, where a button in them
/// begins, and what is kept beside its words.
const LINE: f64 = 22.;
const LINE_X: f64 = TEXT + 3.;
const LINE_PAD: f64 = 6.;
/// How far something is: the bar, and what is beside it.
const BAR: (f64, f64) = (120., 4.);
const BAR_AFTER: f64 = 8.;
const BAR_GAP: f64 = 7.;
/// Beside a link's words, and between two of them for the dot.
const LINK_PAD: f64 = 5.;
const DOT: f64 = 10.;
/// All three lines at the least, and what parts them from the card.
const LINES: f64 = 79.;
const CARD_GAP: f64 = 9.;

/// How high it all is over the card with one line to say, in points.
pub(super) fn high(whole: bool) -> f64 {
    LINES + CARD_GAP + if whole { SWITCH + SWITCH_GAP } else { 0. }
}

/// The first line: a name with something behind it, one alone, or the field
/// it is written in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Name {
    Opens(String),
    /// Of work without a project the computer, with all of them behind it.
    Computer(String),
    Alone(String),
    Written,
}

/// What the tile shows.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Face {
    /// A project's letters, in its colour.
    Letters(String, usize),
    /// Those of what is not there yet: grey, in a dashed edge.
    Soon(String),
    Nothing(Icon),
    Computer,
}

/// Where each part of it is, in pixels.
pub(super) struct Lead {
    pub rect: Rect,
    pub kinds: Option<(Rect, Vec<(Rect, Kind)>)>,
    tile: Rect,
    pub name: Rect,
    pub named: Name,
    /// The computer's name; a button where another can be chosen.
    pub at: Option<(Rect, String)>,
    pub others: bool,
    /// The folder above the one that is made, behind which the others are,
    /// and that one's own name; or the whole way of one that is there.
    pub way: Option<(Rect, String)>,
    pub leaf: Option<(Rect, String)>,
    pub path: Option<(Rect, String)>,
    pub lines: Vec<(Rect, String)>,
    bar: Option<Rect>,
    percent: Option<(Rect, String)>,
    pub links: Vec<Rect>,
    pub says: Says,
}

impl Lead {
    /// The words of the sentence, on one line.
    fn words(&self) -> String {
        self.lines.iter().map(|(_, line)| line.as_str()).collect::<Vec<_>>().join(" ")
    }
}

impl NewWorkspace {
    /// Who starts, as far as the sentence and the button ask.
    pub(super) fn who(&self) -> Who {
        let shell = self.agent.is_empty() && self.lacks.is_none();
        let words = !self.composer.text().trim().is_empty() || !self.composer.files.is_empty();
        Who { words, terminal: self.lacks.is_none() && !(self.chat && self.can_chat()), shell, lacks: self.lacks.is_some(), into: self.goes_into() }
    }

    /// The kinds there are to choose from: a conversation that goes on in a
    /// project has two.
    pub(super) fn kinds(&self) -> &'static [Kind] {
        &Kind::ALL[..if self.aim.turn.is_some() { 2 } else { 3 }]
    }

    /// The one sentence there is to say: what became of the last try, what
    /// is in the way, and then what is so.
    pub(super) fn says(&self, world: &World<'_>) -> Says {
        let says = self.aim.says(world, &self.asked, &self.who());
        let note = if says.stops() || self.aim.turn.is_some() { None } else { self.note(world.bar(&self.aim.at)) };
        if let Some((why, bad)) = &self.says {
            let said = if *bad { Says::bad(why.clone()) } else { Says::warns(why.clone()) };
            // What has to come before a start still does.
            return Says { next: says.next.or_else(|| note?.next), ..said };
        }
        // Words that wait under those on the page are named before what it
        // makes: nothing else shows that they are not lost.
        let waits = |note: &Says| self.link_says().is_some() || self.kept_note.as_ref().is_some_and(|(kept, _)| *kept == note.words);
        note.filter(|note| note.stops() || says.words.is_empty() || self.with_others() || waits(note)).unwrap_or(says)
    }

    /// The step before a start, where there is one: to wait, while what was
    /// pressed is not there yet, or its computer was lost this moment.
    pub(super) fn next(&self, says: &Says) -> Option<(String, Do)> {
        match self.begun {
            Some(words) => Some((words.to_owned(), Do::Wait)),
            None => self.aim.next(says, &self.who()).or_else(|| self.connection.disconnected().then(|| ("Connecting…".to_owned(), Do::Wait))),
        }
    }

    fn face(&self, world: &World<'_>) -> Face {
        let bar = world.bar(&self.aim.at);
        let name = self.aim.named(world);
        let letters = |name: &str| bar.tile("", name).0;
        let coloured = || {
            let (letters, hue) = bar.tile(&self.aim.stands_in(world).unwrap_or_default(), &name);
            Face::Letters(letters, hue)
        };
        match (self.aim.kind, &self.aim.on) {
            (Kind::NoProject, _) => Face::Computer,
            (Kind::New, _) if self.aim.own().is_some() => coloured(),
            (Kind::New, _) if self.aim.spelled().is_none() => Face::Nothing(Icon::Plus),
            (Kind::New, _) | (_, On::Repository(_) | On::Lost(_)) => Face::Soon(letters(&name)),
            (_, On::Nothing) => Face::Nothing(Icon::Folder),
            (_, On::Project(_) | On::Folder(_) | On::Arriving(_)) => coloured(),
        }
    }

    fn name(&self, world: &World<'_>, room: Room) -> Name {
        let name = visible(&self.aim.named(world));
        match self.aim.kind {
            Kind::New if self.aim.own().is_some() => if self.aim.owns().len() > 1 { Name::Opens(name) } else { Name::Alone(name) },
            Kind::New => Name::Written,
            Kind::NoProject if room.whole && world.many() => Name::Computer(name),
            Kind::Existing if room.whole => Name::Opens(name),
            _ => Name::Alone(name),
        }
    }

    /// Lays it out from `y` down, as wide as `column`; and how high it is,
    /// with what parts it from the card.
    pub(super) fn lay_lead(&self, world: &World<'_>, room: Room, column: Rect, y: i32) -> (Lead, i32) {
        let scale = room.scale;
        let px = |n: f64| (n * scale).round() as i32;
        let wide = |style: Style, words: &str| (style.wide(words) * scale).ceil() as i32 + 1;
        let mut top = y;
        let kinds = room.whole.then(|| {
            let all = self.kinds();
            let whole = |air: f64| all.iter().map(|kind| wide(Style::Quiet, kind.title()) + 2 * px(air)).sum::<i32>() + 2 * px(INSIDE);
            let air = if whole(AIR) <= column.width { AIR } else { AIR_NARROW };
            // Narrower still, each has its part of what there is.
            let share = if whole(air) <= column.width { i32::MAX } else { (column.width - 2 * px(INSIDE)) / all.len() as i32 };
            let mut x = column.x + px(INSIDE);
            let each: Vec<(Rect, Kind)> = all
                .iter()
                .map(|&kind| {
                    let r = Rect { x, y: top + px(INSIDE), width: (wide(Style::Quiet, kind.title()) + 2 * px(air)).min(share), height: px(SWITCH) - 2 * px(INSIDE) };
                    x += r.width;
                    (r, kind)
                })
                .collect();
            let rect = Rect { x: column.x, y: top, width: x + px(INSIDE) - column.x, height: px(SWITCH) };
            top += px(SWITCH + SWITCH_GAP);
            (rect, each)
        });
        let tile = Rect { x: column.x + px(4.), y: top + px(TILE_DOWN), width: px(TILE), height: px(TILE) };

        // What.
        let left = column.x + px(TEXT);
        let right = column.x + column.width;
        let named = self.name(world, room);
        let name = match &named {
            Name::Written => {
                let typed = px(Style::Display.wide(&self.aim.name.value) + 30.);
                Rect { x: left, y: top, width: crate::between(typed, px(FIELD.0), px(FIELD.1)).min(right - left), height: px(NAME) }
            }
            Name::Opens(name) | Name::Computer(name) => {
                let name = if name.is_empty() { UNCHOSEN } else { name };
                Rect { x: left, y: top, width: (wide(Style::Display, name) + px(2. * PAD + PAD + ARROW)).min(right - left), height: px(NAME) }
            }
            Name::Alone(name) => Rect { x: left, y: top, width: (wide(Style::Display, name) + px(2. * PAD)).min(right - left), height: px(NAME) },
        };

        // Where: the computer only where there are several, and the folder
        // unless what was written is no name.
        let says = self.says(world);
        let line = Rect { x: column.x + px(LINE_X), y: top + px(NAME + 1.), width: 0, height: px(LINE) };
        let mut x = line.x;
        // A conversation stays on its computer: that is said and cannot be
        // changed.
        let turn = self.aim.turn.as_ref();
        let chosen = turn.is_some() || self.aim.kind == Kind::New || self.aim.kind == Kind::Existing && self.aim.on != On::Nothing;
        let others = room.whole && turn.is_none();
        let at = (world.many() && chosen).then(|| {
            let name = cut(Style::Quiet, &visible(world.called(&self.aim.at)), (right - x) / 2, scale);
            let width = px(LINE_PAD + 14. + 6.) + wide(Style::Quiet, &name) + if others { px(6. + 9. + LINE_PAD) } else { px(LINE_PAD) };
            let r = Rect { x, width, ..line };
            x += width + px(3.);
            (r, name)
        });
        let (mut way, mut leaf, mut path) = (None, None, None);
        let there = world.find(&self.aim.at);
        let neither = turn.is_some_and(|turn| turn.neither());
        if !says.alone && !neither && let Some(there) = there {
            let makes = self.aim.kind == Kind::New && self.aim.own().is_none() || self.aim.kind == Kind::Existing && matches!(self.aim.on, On::Repository(_));
            if makes {
                let parent = self.aim.parent(world).map(|parent| there.short(&parent)).unwrap_or_default();
                let own = format!("/{}", self.aim.slot(world).map_or_else(|| "…".to_owned(), |(_, leaf)| visible(&leaf)));
                let room = right - x - px(2. * LINE_PAD + 6. + 9.);
                // The name of the folder stays as long as there is half of
                // the line for it; the way to it gives way from its front.
                let tail = wide(Style::Quiet, &own).min(room / 2);
                let parent = the::fit_path(&visible(&parent), Style::Quiet, room - tail, scale);
                let width = wide(Style::Quiet, &parent) + px(2. * LINE_PAD + 6. + 9.);
                way = Some((Rect { x, width, ..line }, parent));
                let own_x = x + width - px(2.);
                leaf = Some((Rect { x: own_x, width: (right - own_x).max(0), ..line }, own));
            } else if let Some(folder) = self.aim.stands_in(world) {
                let shown = if self.aim.kind == Kind::NoProject && self.aim.folder.is_empty() { folder } else { there.short(&folder) };
                let x = if at.is_some() { x + px(1.) } else { x + px(LINE_PAD) };
                path = Some((Rect { x, width: right - x, ..line }, the::fit_path(&visible(&shown), Style::Quiet, right - x, scale)));
            }
        }

        // The sentence: its words, how far something is, and what one can
        // do besides, each on the next line where it has no room.
        let first = Rect { x: line.x + px(LINE_PAD), y: line.y + line.height, width: right - line.x - px(LINE_PAD), height: px(LINE) };
        let mut lines: Vec<(Rect, String)> = Vec::new();
        if !says.words.is_empty() {
            for (n, words) in super::card::wrapped(Style::Quiet, &says.words, first.width, scale).into_iter().enumerate() {
                lines.push((Rect { y: first.y + px(LINE * n as f64), ..first }, words));
            }
        }
        let mut row = lines.last().map_or(first, |(r, _)| *r);
        let mut x = row.x + lines.last().map_or(0, |(_, words)| wide(Style::Quiet, words));
        let mut fits = |x: &mut i32, before: i32, width: i32| {
            if *x > first.x && *x + before + width > right {
                row = Rect { y: row.y + row.height, ..first };
                *x = first.x;
            } else {
                *x += before;
            }
            let r = Rect { x: *x, width: width.min(right - *x), ..row };
            *x += width;
            r
        };
        let (mut bar, mut percent) = (None, None);
        if let Some(n) = says.percent {
            let words = format!("{n}%");
            let r = fits(&mut x, px(BAR_AFTER), px(BAR.0 + BAR_GAP) + wide(Style::Quiet, "100%"));
            bar = Some(Rect { y: r.y + (r.height - px(BAR.1)) / 2, width: px(BAR.0), height: px(BAR.1), ..r });
            percent = Some((Rect { x: r.x + px(BAR.0 + BAR_GAP), width: r.width - px(BAR.0 + BAR_GAP), ..r }, words));
        }
        let mut links = Vec::new();
        for (n, (words, _)) in says.links.iter().enumerate() {
            links.push(fits(&mut x, if n == 0 { 0 } else { px(DOT - LINK_PAD) }, wide(Style::Title, words) + 2 * px(LINK_PAD)));
        }
        let foot = row.y + row.height;
        let bottom = foot.max(top + px(LINES));
        let rect = Rect { x: column.x, y, width: column.width, height: bottom - y };
        (Lead { rect, kinds, tile, name, named, at, others, way, leaf, path, lines, bar, percent, links, says }, bottom + px(CARD_GAP) - y)
    }

    /// The part of it at a pixel.
    pub(super) fn at_lead(&self, lead: &Lead, x: f64, y: f64) -> Option<Part> {
        if let Some((_, each)) = &lead.kinds
            && let Some((_, kind)) = each.iter().find(|(r, _)| r.contains(x, y))
        {
            return Some(Part::Kind(*kind));
        }
        if lead.name.contains(x, y) {
            return match lead.named {
                Name::Opens(_) => Some(Part::Project),
                Name::Computer(_) => Some(Part::Computer),
                Name::Written => Some(Part::Written),
                Name::Alone(_) => None,
            };
        }
        if lead.at.as_ref().is_some_and(|(r, _)| lead.others && r.contains(x, y)) {
            return Some(Part::Computer);
        }
        if lead.way.as_ref().is_some_and(|(r, _)| r.contains(x, y)) {
            return Some(Part::Way);
        }
        lead.links.iter().position(|r| r.contains(x, y)).map(Part::Link)
    }

    /// Draws it, and tells where the caret of the name's field is.
    pub(super) fn draw_lead(&self, p: &mut Paint<'_, '_>, world: &World<'_>, theme: &Theme, lead: &Lead, room: Room) -> Option<Rect> {
        let c = &theme.chrome;
        let keys = room.keys && !self.over();
        let lit = |part: Part, r: Rect| the::lit(r, self.hover == Some(part)) || self.held == Some(part);
        if let Some((rect, each)) = &lead.kinds {
            let chosen = each.iter().position(|(_, kind)| *kind == self.aim.kind);
            let hover = each.iter().position(|(_, kind)| self.hover == Some(Part::Kind(*kind)));
            let rects: Vec<Rect> = each.iter().map(|(r, _)| *r).collect();
            let words: Vec<String> = each.iter().map(|(r, kind)| cut(Style::Quiet, kind.title(), r.width, p.scale)).collect();
            let words: Vec<&str> = words.iter().map(String::as_str).collect();
            the::segmented(p, *rect, &rects, &words, chosen, hover, State::REST.focused(keys && matches!(self.focus, Part::Kind(_))), theme);
        }
        let r = lead.tile;
        match self.face(world) {
            Face::Computer => {
                let (ink, under) = theme.hue(3);
                p.fill(r, TILE_ROUND, under);
                p.sized(r, Icon::Monitor, SIGN + 1., ink);
            }
            Face::Letters(letters, hue) => {
                let (ink, under) = theme.hue(hue);
                p.fill(r, TILE_ROUND, under);
                p.text(r, &letters, Style::Headline, Align::Center, ink);
            }
            Face::Nothing(icon) => {
                p.fill(r, TILE_ROUND, c.tile);
                p.sized(r, icon, SIGN, c.secondary);
            }
            Face::Soon(letters) => {
                the::dashed(p, r, TILE_ROUND, 1.4, tint(c.label, 0x4d), tint(theme.background, 0xff));
                p.text(r, &letters, Style::Headline, Align::Center, c.secondary);
            }
        }

        let mut caret = None;
        let r = lead.name;
        match &lead.named {
            Name::Written => {
                let focused = keys && self.focus == Part::Written;
                let inner = the::field(p, r, State::REST.focused(focused), theme);
                caret = self.aim.name.paint_in(Style::Display, p, theme, inner, focused, UNNAMED).filter(|_| focused);
            }
            Name::Opens(name) | Name::Computer(name) => {
                let part = if matches!(lead.named, Name::Computer(_)) { Part::Computer } else { Part::Project };
                if lit(part, r) || self.finder.is_some() {
                    p.fill(r, PAD, theme.over());
                }
                if keys && self.focus == part {
                    the::ring(p, r, PAD, theme);
                }
                let words = Rect { x: r.x + p.px(PAD), width: r.width - p.px(3. * PAD + ARROW), ..r };
                let (name, ink) = if name.is_empty() { (UNCHOSEN, c.secondary) } else { (name.as_str(), c.label) };
                p.text(words, &cut(Style::Display, name, words.width, p.scale), Style::Display, Align::Start, ink);
                let arrow = Rect { x: r.x + r.width - p.px(PAD + ARROW), y: r.y + p.px(2.), width: p.px(ARROW), ..r };
                p.sized(arrow, Icon::Down, ARROW, c.secondary);
            }
            Name::Alone(name) => {
                let words = Rect { x: r.x + p.px(PAD), width: r.width - p.px(PAD), ..r };
                p.text(words, &cut(Style::Display, name, words.width, p.scale), Style::Display, Align::Start, c.label);
            }
        }

        if let Some((r, name)) = &lead.at {
            let over = lead.others && lit(Part::Computer, *r);
            if over {
                p.fill(*r, size::HIGHLIGHT, theme.over());
            }
            if keys && self.focus == Part::Computer {
                the::ring(p, *r, size::HIGHLIGHT, theme);
            }
            // One that is not the one in front of you stands out, where it was
            // chosen.
            let far = self.aim.at != "local" && self.aim.turn.is_none();
            let ink = if over || far { c.label } else { c.secondary };
            p.sized(Rect { x: r.x + p.px(LINE_PAD), width: p.px(14.), ..*r }, Icon::Monitor, 14., ink);
            let x = r.x + p.px(LINE_PAD + 14. + 6.);
            p.text(Rect { x, width: r.x + r.width - x, ..*r }, name, if far { Style::Title } else { Style::Quiet }, Align::Start, ink);
            if lead.others {
                p.sized(Rect { x: r.x + r.width - p.px(LINE_PAD + 9.), width: p.px(9.), ..*r }, Icon::Down, 9., c.tertiary);
            }
        }
        if let Some((r, parent)) = &lead.way {
            let over = lit(Part::Way, *r) || self.way.is_some();
            if over {
                p.fill(*r, size::HIGHLIGHT, theme.over());
            }
            if keys && self.focus == Part::Way {
                the::ring(p, *r, size::HIGHLIGHT, theme);
            }
            p.text(Rect { x: r.x + p.px(LINE_PAD), width: r.width - p.px(LINE_PAD), ..*r }, parent, Style::Quiet, Align::Start, if over { c.label } else { c.secondary });
            p.sized(Rect { x: r.x + r.width - p.px(LINE_PAD + 9.), width: p.px(9.), ..*r }, Icon::Down, 9., c.tertiary);
        }
        for (r, words) in lead.leaf.iter().chain(&lead.path) {
            p.text(*r, &cut(Style::Quiet, words, r.width, p.scale), Style::Quiet, Align::Start, c.secondary);
        }

        // The sentence lights up where a press or Return asked for more than
        // there is.
        if self.flashes() && let Some((first, _)) = lead.lines.first() {
            let last = lead.lines.last().map_or(first, |(r, _)| r);
            let width = lead.lines.iter().map(|(_, words)| p.px(Style::Quiet.wide(words))).max().unwrap_or(0) + p.px(2. * LINE_PAD);
            p.fill(Rect { x: first.x - p.px(LINE_PAD), width: width.min(first.width + p.px(LINE_PAD)), height: last.y + last.height - first.y, ..*first }, size::HIGHLIGHT, tint(theme.accent(), 0x38));
        }
        let ink = match (lead.says.bad, lead.says.warns) {
            (true, _) => theme.status_label("error"),
            (_, true) => theme.status_label("blocked"),
            _ => c.secondary,
        };
        for (r, words) in &lead.lines {
            p.text(Rect { width: r.width + 1, ..*r }, words, Style::Quiet, Align::Start, ink);
        }
        if let (Some(r), Some(percent)) = (lead.bar, lead.says.percent) {
            p.fill(r, BAR.1 / 2., tint(c.label, 0x1f));
            let done = (r.width * i32::from(percent.min(100)) / 100).max(r.height);
            p.fill(Rect { width: done, ..r }, BAR.1 / 2., tint(theme.blue(), 0xff));
        }
        if let Some((r, words)) = &lead.percent {
            p.text(*r, words, Style::Quiet, Align::Start, c.secondary);
        }
        for (n, (r, (words, _))) in lead.links.iter().zip(&lead.says.links).enumerate() {
            let part = Part::Link(n);
            if n > 0 && lead.links[n - 1].y == r.y {
                p.text(Rect { x: r.x - p.px(DOT - LINK_PAD), width: p.px(DOT - LINK_PAD), ..*r }, "·", Style::Quiet, Align::Center, c.tertiary);
            }
            if lit(part, *r) {
                p.fill(*r, size::HIGHLIGHT, theme.over());
            }
            if keys && self.focus == part {
                the::ring(p, *r, size::HIGHLIGHT, theme);
            }
            p.text(Rect { x: r.x + p.px(LINK_PAD), width: r.width - p.px(LINK_PAD), ..*r }, words, Style::Title, Align::Start, c.label);
        }
        caret
    }

    pub(super) fn describe_lead(&self, out: &mut String, world: &World<'_>, lead: &Lead) {
        let focus = |part: Part| if self.focus == part { " focus" } else { "" };
        for (r, kind) in lead.kinds.iter().flat_map(|(_, each)| each) {
            let word = match kind {
                Kind::Existing => "existing",
                Kind::New => "new",
                Kind::NoProject => "none",
            };
            let _ = writeln!(out, "new-kind {word} {r}{}{} {}", if *kind == self.aim.kind { " on" } else { "" }, focus(Part::Kind(*kind)), kind.title());
        }
        let face = match self.face(world) {
            Face::Computer => "computer".to_owned(),
            Face::Letters(letters, _) => format!("letters {letters}"),
            Face::Soon(letters) => format!("soon {letters}"),
            Face::Nothing(icon) => format!("nothing {}", if icon == Icon::Plus { "plus" } else { "folder" }),
        };
        let _ = writeln!(out, "new-tile page {} {face}", lead.tile);
        let name = match &lead.named {
            Name::Written => visible(&self.aim.name.value),
            Name::Opens(name) if name.is_empty() => UNCHOSEN.to_owned(),
            Name::Opens(name) | Name::Computer(name) | Name::Alone(name) => name.clone(),
        };
        let _ = writeln!(out, "new-lead page {} {name}", lead.rect);
        match &lead.named {
            Name::Written => {
                let _ = writeln!(out, "new-project field {}{}{} text {name} | {UNNAMED}", lead.name, focus(Part::Written), self.aim.name.describe());
            }
            Name::Opens(_) => {
                let _ = writeln!(out, "chip project {}{} {name}", lead.name, focus(Part::Project));
            }
            Name::Computer(_) => {
                let _ = writeln!(out, "chip computer {}{} {name}", lead.name, focus(Part::Computer));
            }
            Name::Alone(_) => {}
        }
        if let Some((r, name)) = &lead.at {
            let what = if lead.others || self.aim.turn.is_none() { "chip computer" } else { "new-at page" };
            let _ = writeln!(out, "{what} {r}{} {name}", focus(Part::Computer));
        }
        if let Some((r, parent)) = &lead.way {
            let _ = writeln!(out, "chip way {r}{} {parent}", focus(Part::Way));
        }
        for (r, words) in lead.leaf.iter().chain(&lead.path) {
            let _ = writeln!(out, "new-folder page {r} {words}");
        }
        if let Some((r, _)) = lead.lines.first() {
            let how = match (lead.says.bad, lead.says.warns) {
                (true, _) => "failed",
                (_, true) => "wrong",
                _ => "plain",
            };
            let _ = writeln!(out, "new-note {how} {r}{} {}", if self.flashes() { " lit" } else { "" }, lead.words());
        }
        if let (Some(r), Some((_, words))) = (lead.bar, &lead.percent) {
            let _ = writeln!(out, "new-progress page {r} {words}");
        }
        for (n, (r, (words, _))) in lead.links.iter().zip(&lead.says.links).enumerate() {
            let _ = writeln!(out, "new-link {n} {r}{} {words}", focus(Part::Link(n)));
        }
    }

    /// The whole way of what the page is about, for the tip of its name.
    pub(super) fn whole_way(&self, world: &World<'_>) -> Option<String> {
        self.aim.stands_in(world).map(|folder| visible(&folder))
    }
}

/// What the first line says while nothing is chosen, and the field of a name
/// while nothing is written.
const UNCHOSEN: &str = "Choose a Project";
const UNNAMED: &str = "Project Name";

//! The MCP Servers page as it is drawn, and as the window's tests read it.
use super::everywhere::{AFTER, BEFORE, Cell, MARK};
use super::fields::Field;
use super::{ALL, DOT, DOTS, Ink, McpPage, Part, Pick, RUNS, Spot, TILE, Zone, as_fits, head_buttons, page_head, runs_at, style_of};
use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    look::{self, State},
    marks, page,
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::{Rgb, Theme, scale},
};
use std::fmt::Write as _;

fn rgb(ink: Ink, theme: &Theme) -> Rgb {
    let c = &theme.chrome;
    match ink {
        Ink::Label => c.label,
        Ink::Second => c.secondary,
        Ink::Third => c.tertiary,
        Ink::Orange => theme.status_label("blocked"),
        Ink::Red => theme.status_label("error"),
    }
}

impl McpPage {
    /// Draws the page; `step` is how far what turns has turned. Where the
    /// caret is, for an input method.
    pub fn draw(&self, size: (usize, usize), scale: f64, step: u8, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        let laid = self.lay_out(size, scale);
        let c = &theme.chrome;
        let mut p = Paint { marks, scale };
        let head_spot = |spot: &Option<Spot>| match spot {
            Some(Spot::Add) => Some(page::Part::Plain(0)),
            Some(Spot::HeadMore) => Some(page::Part::More),
            _ => None,
        };
        let buttons = head_buttons(self.cannot_add());
        let lit = page::Lit { hover: head_spot(&self.hover), pressed: head_spot(&self.held), keys: head_spot(&self.focus) };
        page::head(&mut p, &laid.page_head, &page_head(&buttons), lit, theme, &mut |_, _, _| {});
        if let Some((whole, each)) = &laid.tabs {
            // The words stand before their dot, both in the middle.
            let room = " ".repeat((DOT / Style::Message.wide(" ")).round() as usize);
            let titles: Vec<String> = self.computers.iter().map(|computer| if self.wants_someone(computer).is_some() { format!("{}{room}", computer.title) } else { computer.title.clone() }).collect();
            let titles: Vec<&str> = std::iter::once(ALL).chain(titles.iter().map(String::as_str)).collect();
            let hover = match self.hover {
                Some(Spot::All) => Some(0),
                Some(Spot::Tab(at)) => Some(at + 1),
                _ => None,
            };
            let state = State::REST.focused(matches!(self.focus, Some(Spot::All | Spot::Tab(_))));
            look::segmented(&mut p, *whole, each, &titles, Some(if self.between.all { 0 } else { self.tab + 1 }), hover, state, theme);
            for (computer, r) in self.computers.iter().zip(&each[1..]) {
                if let Some(ink) = self.wants_someone(computer) {
                    let dot = p.px(6.);
                    p.fill(Rect { x: r.x + r.width - p.px(10.) - dot, y: r.y + (r.height - dot) / 2, width: dot, height: dot }, 3., tint(rgb(ink, theme), 0xff));
                }
            }
        }
        let hair = p.px(1.).max(1);
        p.fill(Rect { height: hair, ..laid.body }, 0., theme.edge());
        if let Some(list) = laid.list {
            p.fill(Rect { x: list.x + list.width, y: list.y, width: hair, height: list.height }, 0., theme.edge());
        }
        let mut caret = None;
        for (part, r, zone) in &laid.parts {
            let view = laid.view(*zone);
            // What is out of sight is not drawn at all.
            if r.y >= view.y + view.height || r.y + r.height <= view.y {
                continue;
            }
            if *zone != Zone::Fixed {
                // A ring round a control at the edge keeps its two points.
                let edge = p.px(2.);
                p.marks.push(Mark::Clip(Some(if *zone == Zone::List { Rect { y: view.y - edge, height: view.height + 2 * edge, ..view } } else { view })));
            }
            let seen = r.y >= view.y && r.y + r.height <= view.y + view.height;
            if let Some(at) = self.draw_part(&mut p, part, *r, seen, step, theme) {
                caret = Some(at);
            }
            if *zone != Zone::Fixed {
                p.marks.push(Mark::Clip(None));
            }
        }
        // A thin bar over the column the pointer is on, as over the rows of
        // Settings.
        let (view, top, most) = match self.over {
            Some(Zone::List) => (laid.rows_view, self.list_top, laid.rows_most),
            _ => (laid.detail_view, self.detail_top, laid.detail_most),
        };
        if most > 0 && self.over.is_some() {
            let track = Rect { y: view.y + p.px(4.), height: view.height - p.px(8.), ..view };
            let height = (track.height * track.height / (track.height + most)).max(p.px(24.));
            let y = track.y + (track.height - height) * crate::between(top, 0, most) / most;
            p.fill(Rect { x: view.x + view.width - p.px(7.), y, width: p.px(4.), height }, 2., tint(c.secondary, 0x6e));
        }
        caret
    }

    fn state(&self, spot: &Spot) -> State {
        State::hover(self.hover.as_ref() == Some(spot)).focused(self.focus.as_ref() == Some(spot))
    }

    fn draw_part(&self, p: &mut Paint<'_, '_>, part: &Part, r: Rect, seen: bool, step: u8, theme: &Theme) -> Option<Rect> {
        let c = &theme.chrome;
        match part {
            Part::Row { pick, name, line, ink, turns, room } => {
                let spot = Spot::Row(pick.clone());
                let chosen = !self.forming() && self.computer().is_some_and(|computer| computer.chosen.as_ref() == Some(pick));
                if chosen || self.hover.as_ref() == Some(&spot) {
                    p.fill(r, scale::HIGHLIGHT, theme.over());
                }
                let own = matches!(pick, Pick::Server(_));
                let tile = Rect { x: r.x + p.px(9.), y: r.y + (r.height - p.px(TILE)) / 2, width: p.px(TILE), height: p.px(TILE) };
                server_tile(p, tile, 16., !own, theme);
                let words = Rect { x: tile.x + tile.width + p.px(11.), width: *room, ..r };
                p.text(Rect { y: r.y + p.px(6.), height: p.px(18.), ..words }, name, Style::Quiet, Align::Start, if own { c.label } else { c.secondary });
                p.text(Rect { y: r.y + p.px(24.), height: p.px(16.), ..words }, line, Style::Message, Align::Start, rgb(*ink, theme));
                let end = r.x + r.width - p.px(12.);
                if *turns {
                    p.sized(Rect { x: end - p.px(12.), width: p.px(12.), ..r }, Icon::Spinner(step), 12., c.tertiary);
                } else if matches!(ink, Ink::Orange | Ink::Red) {
                    let dot = p.px(8.);
                    p.fill(Rect { x: end - dot, y: r.y + (r.height - dot) / 2, width: dot, height: dot }, 4., tint(rgb(*ink, theme), 0xff));
                }
            }
            Part::Tile(quiet) => server_tile(p, r, 20., *quiet, theme),
            Part::Agent(id) => marks::tile(p, r, crate::agents::Agent::offered(id), theme),
            Part::Words(words, style, ink) => p.text(r, words, *style, Align::Start, rgb(*ink, theme)),
            Part::Middle(words, style, ink) => p.text(r, words, *style, Align::Center, rgb(*ink, theme)),
            Part::Icon(icon, points, ink) => p.sized(r, *icon, *points, rgb(*ink, theme)),
            Part::Spinner => p.sized(r, Icon::Spinner(step), 12., c.tertiary),
            Part::Button(spot, words, kind, off) => {
                let icon = (*spot == Spot::AddValue).then_some(Icon::Plus);
                look::button(p, r, words, icon, *kind, self.state(spot).off(*off), theme);
            }
            Part::Small(spot, words, off) => {
                look::small(p, r, words, self.state(spot).off(*off), theme);
            }
            Part::Switch(agent, on) => look::switch(p, r, *on, self.state(&Spot::Use(agent.clone())), theme),
            Part::Runs(address) => {
                let (whole, each) = runs_at(r, p.scale);
                let of = |spot: &Option<Spot>| if let Some(Spot::Runs(address)) = spot { Some(usize::from(*address)) } else { None };
                look::segmented(p, whole, &each, &RUNS, Some(usize::from(*address)), of(&self.hover), State::REST.focused(of(&self.focus).is_some()), theme);
            }
            Part::Field(field) => return self.draw_field(p, *field, r, seen, theme),
            Part::Back(agent) => {
                let spot = Spot::Back(agent.clone());
                let focused = self.focus.as_ref() == Some(&spot);
                look::field(p, r, State::REST.focused(focused), theme);
                let computer = self.computer()?;
                let signing = computer.signing_in(&computer.chosen_server()?.name, agent)?;
                if seen {
                    return signing.back.paint_in(Style::Mono, p, theme, self.text_rect(&spot, r, p.scale), focused, "http://localhost…");
                }
            }
            Part::Eye(field, open) => {
                let state = self.state(&Spot::Eye(*field));
                if state.focus {
                    look::ring(p, r, scale::HIGHLIGHT, theme);
                }
                if state.hover {
                    p.fill(r, scale::HIGHLIGHT, theme.over());
                }
                p.sized(r, Icon::Eye, 15., if *open { theme.accent() } else { c.secondary });
            }
            Part::Cross(at) => {
                let state = self.state(&Spot::Cross(*at));
                let side = p.px(24.);
                let face = Rect { x: r.x + (r.width - side) / 2, y: r.y + (r.height - side) / 2, width: side, height: side };
                if state.focus {
                    look::ring(p, face, scale::HIGHLIGHT, theme);
                }
                if state.hover {
                    p.fill(face, scale::HIGHLIGHT, theme.over());
                }
                p.sized(r, Icon::Close, 12., if state.hover { c.label } else { c.secondary });
            }
            Part::Saved => p.saved(r, theme),
            Part::Tools(count, open) => {
                let state = self.state(&Spot::Tools);
                if state.focus {
                    look::ring(p, r, scale::HIGHLIGHT, theme);
                }
                p.sized(Rect { width: p.px(14.), ..r }, if *open { Icon::Down } else { Icon::Right }, 12., if state.hover { c.label } else { c.secondary });
                p.text(Rect { x: r.x + p.px(20.), width: r.width - p.px(20.), ..r }, &tools(*count), Style::Headline, Align::Start, c.label);
            }
            Part::Said => {
                p.fill(r, 8., tint(c.label, 0x0c));
                let focused = self.focus == Some(Spot::Said);
                if focused {
                    look::ring(p, r, 8., theme);
                }
                if let Some(open) = self.computer().and_then(|computer| computer.open.as_ref()) {
                    // Read, not written: no caret of it is told.
                    open.said.draw_focused(p, r, theme, "", focused);
                }
            }
            Part::Paste => {
                let form = self.computer()?.form.as_ref()?;
                let focused = self.focus == Some(Spot::Paste);
                look::field(p, r, State::REST.focused(focused).off(self.computer()?.adding()), theme);
                let at = form.paste.draw_focused(p, r, theme, super::add::PLACEHOLDER, focused);
                return focused.then_some(at);
            }
            Part::Draft { at, name, named, says, said, beside, ink, open } => {
                let state = self.state(&Spot::Draft(*at));
                if state.hover || *open {
                    p.fill(r, scale::HIGHLIGHT, theme.over());
                }
                if state.focus {
                    look::ring(p, r, scale::HIGHLIGHT, theme);
                }
                let end = Rect { x: r.x + r.width - p.px(22.), width: p.px(14.), ..r };
                p.sized(end, if *open { Icon::Down } else { Icon::Right }, 12., c.secondary);
                // Beside each other, or as a row of the list has them.
                let line = |at: &Rect, top: f64, high: f64| if *beside { *at } else { Rect { y: r.y + p.px(top), height: p.px(high), ..*at } };
                let (named, said) = (line(named, 6., 18.), line(said, 24., 16.));
                p.text(named, name, Style::Entry, Align::Start, c.label);
                p.text(said, says, Style::Message, if *beside { Align::End } else { Align::Start }, rgb(*ink, theme));
            }
            Part::Tick(at, on) => {
                let side = p.px(scale::CHECK);
                let check = Rect { x: r.x + p.px(8.), y: r.y + (r.height - side) / 2, width: side, height: side };
                look::check(p, check, *on, self.state(&Spot::Tick(*at)), theme);
            }
            Part::Name { server, line } => {
                let state = self.state(&Spot::Name(server.clone()));
                if state.hover {
                    p.fill(r, scale::HIGHLIGHT, theme.over());
                }
                if state.focus {
                    look::ring(p, r, scale::HIGHLIGHT, theme);
                }
                let tile = Rect { y: r.y + (r.height - p.px(TILE)) / 2, width: p.px(TILE), height: p.px(TILE), ..r };
                server_tile(p, tile, 16., false, theme);
                let x = tile.x + tile.width + p.px(11.);
                let words = Rect { x, width: r.x + r.width - x, ..r };
                p.text(Rect { y: r.y + p.px(1.), height: p.px(18.), ..words }, server, Style::Quiet, Align::Start, c.label);
                p.text(Rect { y: r.y + p.px(19.), height: p.px(16.), ..words }, &as_fits(line, Style::Message, words.width, p.scale), Style::Message, Align::Start, c.tertiary);
            }
            Part::Cell { server, computer, title, cell, says, .. } => self.draw_cell(p, r, cell, title, says, self.state(&Spot::Cell(server.clone(), computer.clone())), step, theme),
            Part::On { computer, title, on } => {
                let side = p.px(scale::CHECK);
                let state = self.state(&Spot::On(computer.clone())).off(self.computer().is_some_and(super::Computer::adding));
                look::check(p, Rect { y: r.y + (r.height - side) / 2, width: side, height: side, ..r }, *on, state, theme);
                p.text(Rect { x: r.x + side + p.px(8.), width: r.width - side - p.px(8.), ..r }, title, Style::Entry, Align::Start, c.label);
            }
            Part::Rule => p.fill(r, 0., theme.edge()),
        }
        None
    }

    /// A cell: one that has the server is filled, and its mark says by its
    /// shape how it stands, a dot where nobody tried it yet. One that has it
    /// not is a quiet ring, and a computer that is not reached a dash.
    #[allow(clippy::too_many_arguments)]
    fn draw_cell(&self, p: &mut Paint<'_, '_>, r: Rect, cell: &Cell, title: &str, says: &str, state: State, step: u8, theme: &Theme) {
        let c = &theme.chrome;
        if cell.there() {
            p.fill(r, 8., c.tile);
        }
        if state.hover {
            p.fill(r, 8., theme.over());
        }
        if state.focus {
            look::ring(p, r, 8., theme);
        }
        let side = p.px(MARK);
        let at = Rect { x: r.x + p.px(BEFORE), y: r.y + (r.height - side) / 2, width: side, height: side };
        let (icon, ink) = match cell {
            Cell::Works(_) => (Some(Icon::Check), theme.status_label("done")),
            Cell::EachSignsIn => (Some(Icon::Lock), c.tertiary),
            Cell::SignIn => (Some(Icon::Lock), theme.status_label("blocked")),
            Cell::Lacks(_) => (Some(Icon::Problem), theme.status_label("blocked")),
            Cell::Failed(_) => (Some(Icon::Failed), theme.status_label("error")),
            Cell::Different(_) | Cell::Untried => (None, c.secondary),
            Cell::Going(_) => (Some(Icon::Spinner(step)), c.secondary),
            Cell::Unread(_) => (Some(Icon::Problem), theme.status_label("error")),
            Cell::Older => (Some(Icon::Refresh), c.tertiary),
            Cell::Empty if state.hover || state.focus => (Some(Icon::Plus), c.secondary),
            Cell::Empty => (Some(Icon::Dot), c.tertiary),
            Cell::Away => (None, c.tertiary),
        };
        let bar = |wide: f64, high: f64| Rect { x: at.x + (side - p.px(wide)) / 2, y: at.y + (side - p.px(high)) / 2, width: p.px(wide), height: p.px(high) };
        let (dot, dash) = (bar(6., 6.), bar(10., 1.5));
        match icon {
            Some(icon) => p.sized(at, icon, MARK, ink),
            // Not the same: a sign of its own, as no icon says it.
            None if matches!(cell, Cell::Different(_)) => p.text(Rect { y: r.y, height: r.height, ..at }, "≠", Style::Dialog, Align::Center, ink),
            None if *cell == Cell::Untried => p.fill(dot, 3., tint(ink, 0xff)),
            None => p.fill(dash, 1., tint(ink, 0x99)),
        }
        let x = at.x + side + p.px(AFTER);
        let words = Rect { x, width: r.x + r.width - p.px(BEFORE) - x, ..r };
        let name = match cell {
            Cell::Empty if !state.hover => c.secondary,
            Cell::Away | Cell::Older => c.tertiary,
            _ => c.label,
        };
        if says.is_empty() {
            p.text(words, title, Style::Entry, Align::Start, name);
        } else {
            p.text(Rect { y: r.y + p.px(3.), height: p.px(16.), ..words }, title, Style::Entry, Align::Start, name);
            p.text(Rect { y: r.y + p.px(18.), height: p.px(15.), ..words }, says, Style::Message, Align::Start, ink);
        }
    }

    /// A field of a server: what stands in it, or dots, or what belongs in
    /// it.
    fn draw_field(&self, p: &mut Paint<'_, '_>, field: Field, r: Rect, seen: bool, theme: &Theme) -> Option<Rect> {
        let fields = self.fields()?;
        let spot = Spot::Field(field);
        let focused = self.focus.as_ref() == Some(&spot);
        look::field(p, r, State::REST.focused(focused), theme);
        if fields.refused(field).is_some() && !focused {
            look::edge_of(p, r, scale::CONTROL, 1.5, tint(theme.status_label("error"), 0xff));
        }
        // One that is partly out of sight shows no words: they would stand
        // over what does not scroll.
        if !seen {
            return None;
        }
        let row = |at: usize| fields.rows.get(at);
        let placeholder = match field {
            Field::Name => "A name",
            Field::Command => "npx -y a-server",
            Field::Address => "https://…",
            Field::ValueName(_) if fields.address => "Name",
            Field::ValueName(_) => "NAME",
            Field::Value(at) if row(at).is_some_and(|row| row.missing) => "Its value",
            Field::Value(at) if row(at).is_some_and(|row| row.dotted()) => DOTS,
            Field::Value(_) => "value",
        };
        let (typed, style, room) = (fields.typed(field)?, style_of(&spot), self.text_rect(&spot, r, p.scale));
        let from = p.marks.len();
        let caret = typed.field.paint_in(style, p, theme, room, focused, placeholder);
        let fits = as_fits(&self.rests_as(field)?, style, room.width, p.scale);
        if !focused && fits != typed.field.value {
            p.marks.truncate(from);
            p.text(room, &fits, style, Align::Start, theme.chrome.label);
        }
        caret
    }

    /// Where everything is, as the window's tests read it.
    pub fn describe(&self, size: (usize, usize), scale: f64) -> String {
        let laid = self.lay_out(size, scale);
        let chosen = self.computer().and_then(|computer| computer.chosen.as_ref()).map_or_else(|| "none".to_owned(), |pick| Spot::Row(pick.clone()).word());
        let (tab, chosen) = if self.between.all { ("all".to_owned(), "none".to_owned()) } else { (self.tab.to_string(), chosen) };
        let mut out = format!("mcp-sheet {} tab={tab} chosen={chosen}{}\n", laid.sheet, if self.forming() { " form" } else { "" });
        for (at, computer) in self.computers.iter().enumerate() {
            let _ = writeln!(
                out,
                "mcp-computer {at} {}{}",
                computer.title,
                match self.wants_someone(computer) {
                    Some(Ink::Red) => " | failed",
                    Some(_) => " | sign in",
                    None => "",
                }
            );
        }
        if self.compares() > 0 {
            let _ = writeln!(out, "mcp-comparing {}", self.compares());
        }
        for (spot, r, zone) in laid.spots() {
            let view = laid.view(zone);
            let focus = if self.focus.as_ref() == Some(&spot) { " focus" } else { "" };
            // Where a press on its middle would not be on it.
            let hidden = if view.contains(f64::from(r.x + r.width / 2), f64::from(r.y + r.height / 2)) { "" } else { " hidden" };
            let _ = writeln!(out, "mcp-button {} {r}{focus}{hidden}", spot.word());
        }
        for (part, r, _) in &laid.parts {
            let _ = match part {
                Part::Row { pick, name, line, ink, turns, .. } => writeln!(out, "mcp-row {} {r} {ink:?}{} | {name} | {line}", Spot::Row(pick.clone()).word(), if *turns { " turns" } else { "" }),
                Part::Words(words, _, ink) | Part::Middle(words, _, ink) => writeln!(out, "mcp-says {ink:?} {r} {words}"),
                Part::Button(spot, words, _, off) | Part::Small(spot, words, off) => writeln!(out, "mcp-words {} {r}{} | {words}", spot.word(), if *off { " off" } else { "" }),
                Part::Switch(agent, on) => writeln!(out, "mcp-switch {agent} {r} {}", if *on { "on" } else { "off" }),
                Part::Tools(count, open) => writeln!(out, "mcp-tools {r} {} | {}", if *open { "open" } else { "closed" }, tools(*count)),
                Part::Draft { at, name, says, .. } => writeln!(out, "mcp-draft {at} {r} | {name} | {says}"),
                Part::Tick(at, on) => writeln!(out, "mcp-tick {at} {r} {}", if *on { "on" } else { "off" }),
                Part::Saved => writeln!(out, "mcp-saved {r}"),
                Part::Name { server, line } => writeln!(out, "mcp-name {r} | {server} | {line}"),
                Part::Cell { server, computer, title, cell, says, sentence } => writeln!(out, "mcp-cell {server}@{computer} {} {r} | {title} | {says} | {sentence}", cell.word()),
                Part::On { computer, title, on } => writeln!(out, "mcp-on {computer} {r} {} | {title}", if *on { "on" } else { "off" }),
                Part::Field(field) => {
                    let row = |at: &usize| self.fields().and_then(|fields| fields.rows.get(*at));
                    let typed = self.fields().and_then(|fields| fields.typed(*field));
                    let value = typed.map(|typed| typed.field.value.clone()).unwrap_or_default();
                    // As it is on the screen.
                    let shown = if self.focus == Some(Spot::Field(*field)) { value.clone() } else { self.rests_as(*field).unwrap_or_default() };
                    let dotted = shown != value || matches!(field, Field::Value(at) if row(at).is_some_and(|row| row.dotted() && !row.value.typed()));
                    writeln!(out, "mcp-field {} {r}{}{} | {shown}", field.word(), if dotted { " dotted" } else { "" }, typed.map(|typed| typed.field.describe()).unwrap_or_default())
                }
                Part::Said => writeln!(out, "mcp-said {r}"),
                Part::Paste => writeln!(out, "mcp-paste {r} | {:?}", self.computer().and_then(|computer| computer.form.as_ref()).map_or("", |form| form.paste.field.value.as_str())),
                _ => Ok(()),
            };
        }
        out
    }
}

/// How many tools a server has, as the line that lists them.
fn tools(count: usize) -> String {
    if count == 1 { "1 tool".into() } else { format!("{count} tools") }
}

/// A server's tile: as the panel of a chat has it, quieter where the server
/// is not in the list.
fn server_tile(p: &mut Paint<'_, '_>, at: Rect, points: f64, quiet: bool, theme: &Theme) {
    let c = &theme.chrome;
    let [r, g, b, alpha] = c.tile;
    p.fill(at, f64::from(at.width) / p.scale * 0.27, [r, g, b, if quiet { alpha / 2 } else { alpha }]);
    p.sized(at, Icon::Server, points, if quiet { c.tertiary } else { c.secondary });
}

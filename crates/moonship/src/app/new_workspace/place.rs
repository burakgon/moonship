//! The menu of where new work goes: the window's own, under Goes In in
//! the card of the place's chip, each choice a title and a line of what
//! will happen, so that it reads the same on every system, shows in a
//! picture and is driven through the seam. Keys as in the window's other
//! menus: the arrows, Return, Esc and a choice's first letter; a press on
//! a row chooses it, one beside it puts the menu away.
use super::*;

/// A choice of the menu: a word the seam knows it by, its title, what will
/// happen, whether it holds, and what it does; nothing where it is the one
/// way there is.
pub(super) struct Way {
    pub word: &'static str,
    pub title: String,
    pub line: String,
    pub holds: bool,
    pub change: Option<Change>,
}

/// Sizes, in points: round the rows, round a row's words, its title and a
/// line of what it says, a rule and the column of the tick; the widest.
const PAD: f64 = 5.;
const INSET: f64 = 9.;
const ROW_PAD: f64 = 7.;
const TITLE: f64 = 18.;
const LINE: f64 = 16.;
const RULE: f64 = 9.;
const TICK: f64 = 22.;
const MOST: f64 = 480.;

/// A choice's row, by its place among the choices: the row, its title,
/// and the lines of what it says.
type Row = (usize, Rect, Rect, Vec<(String, Rect)>);

/// Where the menu is, in pixels: its card, each choice's row, and the
/// rules.
pub(super) struct Laid {
    pub card: Rect,
    pub rows: Vec<Row>,
    pub rules: Vec<Rect>,
}

/// A folder as its computer has it: from `~` on this one.
fn shown_folder(root: &str, local: bool) -> String {
    let home = std::env::var("HOME").ok().filter(|home| local && home.starts_with('/') && home.len() > 1);
    match home.and_then(|home| root.strip_prefix(&home).map(str::to_owned)) {
        Some(rest) if rest.starts_with('/') => format!("~{rest}"),
        _ => root.to_owned(),
    }
}

/// A line in the lines it takes in `room` points.
fn wrapped(text: &str, room: f64) -> Vec<String> {
    let ranges = Style::Message.face(|font| crate::app::multiline::lines_in(text, room, font, |s| font.and_then(|f| f.line(s)).map_or(s.chars().count() as f64 * 6.5, |l| l.bounds().0)));
    ranges.into_iter().map(|range| text[range].trim_end().to_owned()).collect()
}

impl NewWorkspace {
    /// What the place offers, in its order: none stands for a rule. A
    /// project without branches has its own folder alone, which says why.
    pub(super) fn places(&self) -> Vec<Option<Way>> {
        let Some(source) = &self.source else { return vec![] };
        let project = visible(&source.project);
        let local = !self.connection.remote();
        let mut folder = shown_folder(&source.root, local);
        if !local {
            folder = format!("{folder} on {}", self.computer());
        }
        if !self.branching() {
            let why = if source.git { "No branch to start from yet" } else { "Not a Git repository" };
            return vec![Some(Way {
                word: "folder",
                title: format!("{project}’s Own Folder"),
                line: format!("{why}: the work happens in the folder itself, {folder}."),
                holds: true,
                change: None,
            })];
        }
        // A folder of its own starts where Start from says: what it held
        // before the project's own folder was chosen.
        let from = if self.place == Place::Folder { self.kept_from.clone() } else { self.place.clone() };
        let here = self.here().to_owned();
        let on = if here.is_empty() { String::new() } else { format!(", on {here}") };
        vec![
            Some(Way {
                word: "own",
                title: "A Folder of Its Own".into(),
                line: format!("A new branch in a folder of its own. {project}'s own folder stays as it is."),
                holds: self.place != Place::Folder,
                change: Some(Change::Place(from)),
            }),
            None,
            Some(Way { word: "folder", title: format!("{project}’s Own Folder"), line: format!("No new branch. The work happens in {folder}{on}."), holds: self.place == Place::Folder, change: Some(Change::Place(Place::Folder)) }),
        ]
    }

    /// Puts the menu away, where it stands, and the card it is on: a press
    /// beside the page.
    pub fn put_places_away(&mut self) {
        self.place_menu = None;
        if self.options {
            self.close_options();
        }
    }

    /// Opens the menu on the choice that holds.
    pub(super) fn open_places(&mut self) {
        let ways = self.places();
        let lit = ways.iter().position(|way| way.as_ref().is_some_and(|way| way.holds)).or_else(|| ways.iter().position(Option::is_some));
        self.place_menu = lit;
    }

    /// Where the menu is: under Goes In, or over it where the page has no
    /// room under it; as wide as its words, in the main area, whose clip it
    /// is drawn in. It stands right under Goes In where it fits whole
    /// there; else it moves left as far as it must and keeps 8 points from
    /// the area's edges.
    pub(super) fn place_laid(&self, form: &page::Form, room: Room) -> Option<Laid> {
        self.place_menu?;
        let chip = form.chips.iter().find(|(part, _)| *part == Part::Place)?.1;
        let ways = self.places();
        let scale = room.scale;
        let px = |n: f64| (n * scale).round() as i32;
        let column = f64::from(form.column.width) / scale;
        let room_for = (column.min(MOST) - 2. * PAD - 2. * INSET - TICK).max(80.);
        let (left, right) = (form.area.x + px(8.), form.area.x + form.area.width - px(8.));
        let widest = ways.iter().flatten().map(|way| Style::Quiet.wide(&way.title).max(Style::Message.wide(&way.line))).fold(0., f64::max);
        let inner = widest.ceil().min(room_for);
        let width = px(inner + TICK + 2. * INSET + 2. * PAD);
        let mut y = PAD;
        let mut rows = Vec::new();
        let mut rules = Vec::new();
        for (n, way) in ways.iter().enumerate() {
            match way {
                None => {
                    rules.push(y + RULE / 2.);
                    y += RULE;
                }
                Some(way) => {
                    let lines = wrapped(&way.line, inner);
                    let high = 2. * ROW_PAD + TITLE + LINE * lines.len() as f64;
                    rows.push((n, y, high, lines));
                    y += high;
                }
            }
        }
        let height = px(y + PAD);
        let x = if chip.x + width <= form.area.x + form.area.width { chip.x } else { (right - width).max(left) };
        let under = chip.y + chip.height + px(4.);
        let bottom = form.area.y + form.area.height - px(8.);
        let top = if under + height > bottom && chip.y - px(4.) - height >= form.area.y { chip.y - px(4.) - height } else { under };
        let card = Rect { x, y: top, width, height };
        Some(Laid {
            card,
            rows: rows
                .into_iter()
                .map(|(n, y, high, lines)| {
                    let row = Rect { x: x + px(PAD), y: top + px(y), width: width - 2 * px(PAD), height: px(high) };
                    let words = row.x + px(INSET + TICK);
                    let title = Rect { x: words, y: row.y + px(ROW_PAD), width: row.x + row.width - px(INSET) - words, height: px(TITLE) };
                    let lines = lines.into_iter().enumerate().map(|(i, line)| (line, Rect { y: title.y + px(TITLE + LINE * i as f64), height: px(LINE), ..title })).collect();
                    (n, row, title, lines)
                })
                .collect(),
            rules: rules.into_iter().map(|y| Rect { x: x + px(PAD + INSET), y: top + px(y), width: width - 2 * px(PAD + INSET), height: px(1.).max(1) }).collect(),
        })
    }

    /// Takes every event while the menu stands.
    pub(super) fn place_input(&mut self, view: View, event: &Event, bar: &Bar, room: Room) -> Outcome {
        let form = self.form(bar, room);
        let Some(laid) = self.place_laid(&form, room) else {
            self.place_menu = None;
            return Outcome::Stay;
        };
        let ways = self.places();
        let lit = self.place_menu.unwrap_or(0);
        let choices: Vec<usize> = ways.iter().enumerate().filter(|(_, way)| way.is_some()).map(|(n, _)| n).collect();
        // A choice's first letter lights the next one it begins.
        let typed: &str = match event {
            Event::Text(text) => text,
            Event::Key(key) if key.kind == Some(KeyKind::Down) && text_keys::types(key) => &key.text,
            _ => "",
        };
        if let Some(letter) = typed.chars().next().map(|c| c.to_lowercase().to_string()) {
            let at = choices.iter().position(|&n| n == lit).unwrap_or(0);
            let next = (1..=choices.len()).map(|step| choices[(at + step) % choices.len()]).find(|&n| ways[n].as_ref().is_some_and(|way| way.title.to_lowercase().starts_with(&letter)));
            if next.is_some() {
                self.place_menu = next;
            }
        }
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) && !key.composing => match key.code {
                0x35 if !key.repeat => self.place_menu = None,
                0x7e | 0x7d => {
                    let at = choices.iter().position(|&n| n == lit).unwrap_or(0);
                    let to = if key.code == 0x7e { at.saturating_sub(1) } else { (at + 1).min(choices.len().saturating_sub(1)) };
                    self.place_menu = choices.get(to).copied();
                }
                0x24 | 0x4c | 0x31 if !key.repeat => self.choose_place(view, lit),
                _ => {}
            },
            Event::Mouse(mouse) => {
                let at = laid.rows.iter().find(|(_, row, ..)| row.contains(mouse.x, mouse.y)).map(|(n, ..)| *n);
                match mouse.kind {
                    MouseKind::Moved => {
                        window::set_pointer(if at.is_some() { Pointer::Link } else { Pointer::Arrow });
                        if at.is_some() {
                            self.place_menu = at;
                        }
                    }
                    MouseKind::Down if mouse.button == 0 => match at {
                        Some(n) => self.choose_place(view, n),
                        None => self.place_menu = None,
                    },
                    _ => {}
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    /// Does what a choice of the menu does, and puts it away.
    fn choose_place(&mut self, view: View, n: usize) {
        self.place_menu = None;
        self.held = None;
        if let Some(Some(Way { change: Some(change), .. })) = self.places().into_iter().nth(n) {
            self.change(view, change);
        }
    }

    pub(super) fn draw_places(&self, p: &mut Paint<'_, '_>, theme: &Theme, laid: &Laid) {
        let c = &theme.chrome;
        let ways = self.places();
        // The window's one menu, its two-line rows as the menu draws them.
        crate::app::look::float(p, laid.card, crate::app::look::Float::Menu, theme);
        for rule in &laid.rules {
            p.fill(*rule, 0., theme.edge());
        }
        for (n, row, title, lines) in &laid.rows {
            let Some(way) = &ways[*n] else { continue };
            if self.place_menu == Some(*n) {
                p.fill(*row, crate::app::theme::scale::HIGHLIGHT, theme.over());
            }
            if way.holds {
                let tick = Rect { x: row.x + p.px(INSET), width: p.px(TICK - 6.), ..*title };
                p.sized(tick, Icon::Check, 13., c.secondary);
            }
            p.text(*title, &way.title, Style::Quiet, Align::Start, c.label);
            for (line, r) in lines {
                p.text(*r, line, Style::Message, Align::Start, c.secondary);
            }
        }
    }

    pub(super) fn describe_places(&self, out: &mut String, laid: &Laid) {
        let ways = self.places();
        let _ = writeln!(out, "new-place-menu page {}", laid.card);
        // Each line whole, however it is wrapped: a path may be broken
        // after a slash.
        for (n, row, ..) in &laid.rows {
            let Some(way) = &ways[*n] else { continue };
            let holds = if way.holds { " holds" } else { "" };
            let lit = if self.place_menu == Some(*n) { " lit" } else { "" };
            let _ = writeln!(out, "new-place {} {row}{holds}{lit} {} | {}", way.word, way.title, way.line);
        }
    }
}

//! Temp projects in the list: each a row of its own after its computer's
//! projects, with a dashed tile where a project has its letters, the mark
//! "Temp" beside its name and its folder under it; and what the "+" of a
//! computer's heading shows while the modifier is held that makes it open
//! one.
use super::*;

/// How tall a temp project's row is: its tile and its name, then its folder.
pub(super) const HEIGHT: f64 = 48.;
/// What the "+" says while it shows the sign, and the mark beside a name.
const SIGN: &str = "New temp project";
const MARK: &str = "Temp";
/// The words whose width the rows and the "+" are placed by.
pub(super) const TEXTS: [(Style, &str); 2] = [(Style::Tab, SIGN), (Style::Age, MARK)];

/// What the list keeps of temp projects from one frame to the next.
#[derive(Default)]
pub(super) struct Temps {
    /// The folder one would open in on the computer in front, while the
    /// "+" shows what the modifier does: none while it shows itself.
    sign: Option<String>,
    /// When this window first saw each temp project, by its id; 0 for one
    /// that was there when the window began to look. Its Core does not
    /// tell when it was made.
    born: HashMap<String, u64>,
    looked: bool,
}

/// The row a place belongs to: itself, or the row its button stands on.
pub(super) fn row(kind: Kind) -> Option<Kind> {
    match kind {
        Kind::Temp(group, row) | Kind::TempMore(group, row) | Kind::TempClose(group, row) => Some(Kind::Temp(group, row)),
        _ => None,
    }
}

/// A rounded outline in dashes, as fills a pixel thick: along each side
/// between its corners, and a dot in each corner.
fn dashes(p: &mut Paint<'_, '_>, r: Rect, ink: [u8; 4]) {
    let (line, dash, gap, corner) = (p.px(1.).max(1), p.px(3.).max(2), p.px(2.).max(1), p.px(3.));
    let run = |length: i32| {
        let count = ((length + gap) / (dash + gap)).max(1);
        let start = (length - count * dash - (count - 1) * gap) / 2;
        (0..count).map(move |at| start + at * (dash + gap))
    };
    for at in run(r.width - 2 * corner) {
        for y in [r.y, r.y + r.height - line] {
            p.fill(Rect { x: r.x + corner + at, y, width: dash, height: line }, 0., ink);
        }
    }
    for at in run(r.height - 2 * corner) {
        for x in [r.x, r.x + r.width - line] {
            p.fill(Rect { x, y: r.y + corner + at, width: line, height: dash }, 0., ink);
        }
    }
    for x in [r.x + line, r.x + r.width - 2 * line] {
        for y in [r.y + line, r.y + r.height - 2 * line] {
            p.fill(Rect { x, y, width: line, height: line }, 0., ink);
        }
    }
}

impl Bar {
    /// The key that makes the "+" of a computer open a temp project: ⌘ on
    /// a Mac, and Ctrl on Linux, where Super alone opens the desktop's
    /// overview.
    pub fn temp_modifier() -> usize {
        if cfg!(target_os = "macos") { desktop::window::modifiers::COMMAND } else { desktop::window::modifiers::CONTROL }
    }

    fn temp_modifier_name() -> &'static str {
        if cfg!(target_os = "macos") { "⌘" } else { "Ctrl" }
    }

    /// Shows at the "+" of each computer that opens temp projects what the
    /// modifier makes of it, with the folder one would open in here; or
    /// with none, the "+" as it is. Whether that is a change.
    pub fn show_temp_sign(&mut self, folder: Option<String>) -> bool {
        if self.list.temps.sign == folder {
            return false;
        }
        self.list.temps.sign = folder;
        true
    }

    /// Whether the "+" of a computer shows the sign now.
    pub(super) fn temp_sign(&self, group: usize) -> bool {
        self.list.temps.sign.is_some() && self.list.groups.get(group).is_some_and(|group| group.temps && group.connected())
    }

    /// The room the sign's words take of a computer's heading.
    pub(super) fn sign_room(&self, group: usize) -> i32 {
        if self.temp_sign(group) { self.wide(Style::Tab, SIGN) + self.px(12.) } else { 0 }
    }

    /// What the tip of a "+" adds where the modifier does something.
    pub(super) fn temp_hint(&self, group: usize) -> String {
        match self.list.groups.get(group) {
            Some(group) if group.temps => format!(" · {}-click: new temp project", Self::temp_modifier_name()),
            _ => String::new(),
        }
    }

    /// The tip of a "+" while it shows the sign: where one would open. On
    /// a computer that is not in front, in its home.
    pub(super) fn sign_tip(&self, group: usize) -> String {
        let Some(group) = self.list.groups.get(group) else { return String::new() };
        match &self.list.temps.sign {
            Some(folder) if group.name == self.list.active => format!("New temp project in {}", self.abbreviate(folder)),
            _ => format!("New temp project in ~ on {}", group.title()),
        }
    }

    /// The tip of the "+" the pointer rests on, as it is now.
    pub fn start_tip(&self) -> Option<String> {
        let (x, y) = self.pointer?;
        matches!(self.place_at(x, y)?.kind, Kind::Start(_)).then(|| self.list_tip(x, y)).flatten().map(Cow::into_owned)
    }

    /// What a press on the "+" of a computer does while the modifier is
    /// held: a temp project there, where its Core opens them.
    pub fn temp_press(&self, x: f64, y: f64, held: bool) -> Option<Action> {
        let Kind::Start(group) = self.place_at(x, y)?.kind else { return None };
        let group = self.list.groups.get(group).filter(|group| held && group.temps)?;
        Some(Action::Temp(group.name.clone()))
    }

    /// The temp project of the computer in front whose name is at a pixel:
    /// a second click there opens the name in place.
    pub fn temp_name_at(&self, x: f64, y: f64) -> Option<String> {
        let place = self.place_at(x, y)?;
        let Kind::Temp(..) = place.kind else { return None };
        let (group, entry) = self.list.entry(place.kind)?;
        let from = place.rect.x + self.px(WORDS);
        let line = Rect { x: from, y: place.rect.y, width: place.rect.x + place.rect.width - from, height: self.px(28.) };
        (group.name == self.list.active && self.projects.ready && line.contains(x, y)).then(|| entry.workspace.clone())
    }

    /// Where the "⋯" of a temp project's row stands, for its menu to open
    /// under it.
    pub fn temp_more(&self, workspace: &str) -> Option<Rect> {
        let of = |place: &&Place| matches!(place.kind, Kind::TempMore(..)) && self.list.entry(place.kind).is_some_and(|(_, entry)| entry.workspace == workspace);
        self.list.places.iter().find(of).map(|place| place.rect)
    }

    /// How many tabs a workspace holds, as the strip counts them.
    pub fn tabs_in(&self, workspace: &str) -> usize {
        self.groups().iter().filter(|(_, ids)| ids.iter().any(|&id| self.workspace_id(id) == Some(workspace))).count()
    }

    /// Notes when each temp project was first seen by this window, and
    /// forgets those that left: asked when a list of projects comes.
    pub(in crate::app::sidebar) fn note_temps(&mut self) {
        if !self.projects.ready {
            return;
        }
        let (now, listed) = (crate::core::seconds(), &self.projects.workspaces);
        let temps = &mut self.list.temps;
        let looked = std::mem::replace(&mut temps.looked, true);
        temps.born.retain(|id, _| listed.iter().any(|ws| ws.temp && ws.id == *id));
        for ws in listed.iter().filter(|ws| ws.temp) {
            temps.born.entry(ws.id.clone()).or_insert(if looked { now } else { 0 });
        }
    }

    /// A temp project as the list shows it: by its own name, apart from
    /// the project its folder may be in, with its agents under it.
    pub(super) fn temp_entry(&self, ws: &Workspace, order: &HashMap<u32, usize>) -> Entry {
        let mut entry = self.entry(ws, 0, true, order);
        let tabs = self.tabs_in(&ws.id);
        let born = self.list.temps.born.get(&ws.id).copied().filter(|&born| born > 0);
        // At its end: what it holds where that is more than a tab, else
        // for how long it has been there, as far as this window saw.
        entry.age = match born {
            _ if tabs > 1 => format!("{tabs} tabs"),
            Some(born) => crate::app::shipping::age(crate::core::seconds(), born),
            None => String::new(),
        };
        entry.name.clone_from(&ws.name);
        entry.shared = 0;
        entry.aside = MARK.into();
        entry.root = format!("temp:{}", ws.id);
        entry.put = None;
        entry.temp = true;
        // Never archived out of the list, whatever its folder's project is.
        entry.archived = false;
        entry.tabs = tabs;
        entry
    }

    /// The menu and the cross at the end of each temp project's row of the
    /// computer in front, shown under the pointer. What a row's computer
    /// can do is known once it is in front.
    pub(super) fn temp_ends(&self, places: &[Place]) -> Vec<Place> {
        let mut ends = Vec::new();
        if !self.projects.ready {
            return ends;
        }
        for place in places {
            let Kind::Temp(group, row) = place.kind else { continue };
            if self.list.groups.get(group).is_none_or(|group| group.name != self.list.active) {
                continue;
            }
            let side = self.px(22.);
            let (end, y) = (place.rect.x + place.rect.width - self.px(6.), place.rect.y + self.px(5.));
            ends.push(Place { rect: Rect { x: end - 2 * side - self.px(2.), y, width: side, height: side }, kind: Kind::TempMore(group, row) });
            ends.push(Place { rect: Rect { x: end - side, y, width: side, height: side }, kind: Kind::TempClose(group, row) });
        }
        ends
    }

    /// A temp project's row: the dashed tile with the prompt, its name and
    /// the mark, at its end how long it has been there or what it holds,
    /// and under the pointer its menu and its cross; then its folder.
    pub(super) fn temp_marks(&self, entry: &Entry, place: &Place, hovered: Option<Kind>, theme: &Theme, p: &mut Paint<'_, '_>) {
        let (c, r) = (&theme.chrome, place.rect);
        let Kind::Temp(group, at) = place.kind else { return };
        let first = Rect { y: r.y + p.px(6.), height: p.px(20.), ..r };
        let side = p.px(20.);
        let tile = Rect { x: r.x + p.px(MIDDLE) - side / 2, y: first.y, width: side, height: side };
        p.sized(tile, Icon::Dashed, 22., c.tertiary);
        p.sized(tile, Icon::Prompt, 12., c.secondary);
        let x = r.x + p.px(WORDS);
        let mut end = r.x + r.width - p.px(10.);
        let ends = [(Kind::TempMore(group, at), Icon::More), (Kind::TempClose(group, at), Icon::Close)];
        let more = self.list.places.iter().find(|one| one.kind == ends[0].0).map(|one| one.rect);
        // They stay while the menu of the "⋯" is open.
        let opened = more.is_some_and(crate::app::look::opened);
        if more.is_some() && (opened || hovered.and_then(row) == Some(place.kind)) {
            for (kind, icon) in ends {
                let Some(button) = self.list.places.iter().find(|one| one.kind == kind) else { continue };
                let on = hovered == Some(kind) || opened && Some(button.rect) == more;
                if on {
                    p.fill(button.rect, 6., c.hover);
                }
                p.sized(button.rect, icon, 15., if on { c.label } else { c.secondary });
            }
            end = r.x + r.width - p.px(58.);
        } else {
            // What a program there wants, where no agent's row tells it.
            if let Some((icon, ink)) = entry.state.icon(entry.inferred, self.spin, theme).filter(|_| entry.agents.is_empty()) {
                p.sized(Rect { x: end - p.px(16.), width: p.px(16.), ..first }, icon, 15., ink);
                end -= p.px(24.);
            }
            if !entry.age.is_empty() {
                let width = self.wide(Style::Age, &entry.age) + 1;
                p.text(Rect { x: end - width, width, ..first }, &entry.age, Style::Age, Align::End, c.tertiary);
                end -= width + p.px(8.);
            }
        }
        let mark = self.wide(Style::Age, MARK) + p.px(10.);
        let after = self.name_marks(&entry.name, 0, Rect { x, width: end - x - mark - p.px(7.), ..first }, Style::Name, c.label, p);
        let height = p.px(15.);
        let chip = Rect { x: after + p.px(7.), y: first.y + (first.height - height) / 2, width: mark, height };
        dashes(p, chip, tint(c.tertiary, 0xd0));
        p.text(chip, MARK, Style::Age, Align::Center, c.secondary);
        let lower = Rect { x, y: r.y + p.px(27.), width: r.x + r.width - p.px(10.) - x, height: p.px(15.) };
        p.text(lower, &entry.folder, Style::Code, Align::Start, c.tertiary);
    }

    /// The "+" of a computer while the modifier is held: the dashed tile
    /// with the prompt, and before it what a click will do.
    pub(super) fn sign_marks(&self, r: Rect, over: bool, theme: &Theme, p: &mut Paint<'_, '_>) {
        let (ink, under) = theme.hue(0);
        let side = p.px(22.);
        let tile = Rect { x: r.x + (r.width - side) / 2, y: r.y + (r.height - side) / 2, width: side, height: side };
        if over {
            p.fill(r, 8., theme.chrome.hover);
        }
        p.fill(tile, 6., under);
        p.sized(tile, Icon::Dashed, 24., ink);
        p.sized(tile, Icon::Prompt, 13., ink);
        let end = tile.x - p.px(7.);
        let from = (end - self.wide(Style::Tab, SIGN) - 1).max(self.px(56.));
        p.text(Rect { x: from, width: end - from, ..r }, SIGN, Style::Tab, Align::End, theme.chrome.label);
    }

    /// A temp project's line of what the window shows, for a test to read:
    /// `temp COMPUTER.NAME rect front|back TERMINAL | FOLDER`, and with it
    /// what stands at its end.
    pub(super) fn describe_temp(&self, place: &Place, out: &mut String) {
        let Some((group, entry)) = self.list.entry(place.kind) else { return };
        let rect = place.rect;
        let helps = |id: u32| entry.helpers.iter().any(|helper| helper.terminal == id);
        let shows = !self.new_work && self.selection().is_some_and(|id| !helps(id) && self.workspace_id(id) == Some(entry.workspace.as_str()));
        let front = if group.name == self.list.active && shows { "front" } else { "back" };
        let name = entry.name.replace(char::is_whitespace, "_");
        let _ = writeln!(out, "temp {}.{name} {rect} {front} {} | {}", group.name, entry.terminal.unwrap_or(0), entry.folder);
        let _ = writeln!(out, "temp-end {}.{name} {rect} {} {}", group.name, entry.tabs, if entry.age.is_empty() { "-" } else { &entry.age });
    }
}

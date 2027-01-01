//! What the panel shows of the devices where no screen is in front: the list
//! of them all, a new one to make, and the apps of one.
use super::*;
use crate::app::text_field::TextField;

#[derive(Default)]
pub(super) enum Page {
    #[default]
    Screen,
    All,
    New(Box<New>),
    Apps(Apps),
}

/// A device to be made.
pub(super) struct New {
    pub system: System,
    /// Which system it runs, and what it is, by their ids.
    pub version: Option<String>,
    pub kind: Option<String>,
    pub name: TextField,
    /// The name is the person's own, and stays as another kind is chosen.
    pub named: bool,
    pub busy: bool,
    pub failed: Option<String>,
}

pub(super) struct Apps {
    pub device: String,
    pub list: Option<Result<Vec<App>, String>>,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct App {
    pub id: String,
    pub name: String,
    /// It came with the system.
    pub systems: bool,
}

impl App {
    pub(super) fn read(told: &J) -> Vec<Self> {
        let word = |one: &J, key: &str| one.str(key).unwrap_or_default().to_owned();
        told.arr("apps").iter().map(|one| Self { id: word(one, "id"), name: word(one, "name"), systems: one.flag("system") }).collect()
    }
}

/// A line of a list.
enum Line {
    Caption(&'static str, Option<System>),
    Device(String),
    App(App),
    Note(String),
}

const ROW: f64 = 42.;

/// Where the parts of the page of a new device stand.
struct Form {
    title: Rect,
    kind: (Rect, Rect),
    version: (Rect, Rect),
    name: (Rect, Rect),
    note: Rect,
    accept: Rect,
    cancel: Rect,
}

fn form(panel: Rect, scale: f64) -> Form {
    let px = |n: f64| (n * scale).round() as i32;
    let width = (panel.width - px(24.)).min(px(420.));
    let inner = Rect { x: panel.x + (panel.width - width) / 2, width, ..panel };
    let title = Rect { y: panel.y + px(46.), height: px(24.), ..inner };
    let mut y = title.y + title.height + px(12.);
    let mut field = || {
        let said = Rect { y, height: px(16.), ..inner };
        let r = Rect { y: y + px(19.), height: px(28.), ..inner };
        y += px(19. + 28. + 12.);
        (said, r)
    };
    let (kind, version, name) = (field(), field(), field());
    let wide = look::button_wide("Create and Start", false, scale);
    let accept = Rect { x: inner.x + inner.width - wide, y: y + px(4.), width: wide, height: px(28.) };
    let wide = look::button_wide("Cancel", false, scale);
    let cancel = Rect { x: accept.x - px(8.) - wide, width: wide, ..accept };
    Form { title, kind, version, name, note: Rect { y: accept.y + px(28. + 12.), height: px(18.), ..inner }, accept, cancel }
}

impl New {
    /// What can be made of that system, as its computer told.
    fn all<'a>(&self, kinds: Option<&'a Result<J, String>>) -> &'a [J] {
        kinds.and_then(|kinds| kinds.as_ref().ok()).map_or(&[], |kinds| kinds.arr(self.system.word()))
    }

    pub(super) fn versions<'a>(&self, kinds: Option<&'a Result<J, String>>) -> Vec<(&'a str, &'a str)> {
        self.all(kinds).iter().filter_map(|one| Some((one.str("id")?, one.str("name")?))).collect()
    }

    /// The kinds that run the system chosen: each with its id, its name and
    /// its family.
    pub(super) fn kinds<'a>(&self, kinds: Option<&'a Result<J, String>>) -> Vec<(&'a str, &'a str, &'a str)> {
        let version = self.all(kinds).iter().find(|one| one.str("id") == self.version.as_deref());
        let of = version.map_or(&[][..], |one| one.arr("kinds"));
        of.iter().filter_map(|one| Some((one.str("id")?, one.str("name")?, one.str("family").unwrap_or_default()))).collect()
    }

    /// The system that the one to be made runs: that of its kind, where only
    /// a part of the one chosen is for it.
    pub(super) fn runs<'a>(&'a self, kinds: Option<&'a Result<J, String>>) -> Option<&'a str> {
        let version = self.all(kinds).iter().find(|one| one.str("id") == self.version.as_deref());
        let kind = version?.arr("kinds").iter().find(|one| one.str("id") == self.kind.as_deref());
        kind.and_then(|kind| kind.str("system")).or(self.version.as_deref())
    }

    /// Chooses what nothing is chosen of: the newest system, and the first
    /// phone it runs on.
    pub(super) fn settles(&mut self, kinds: Option<&Result<J, String>>, taken: &[String]) {
        let versions = self.versions(kinds);
        if !versions.iter().any(|(id, _)| Some(*id) == self.version.as_deref()) {
            let phones = |id: &str| id.contains("iOS") || self.system == System::Android;
            self.version = versions.iter().find(|(id, _)| phones(id)).or(versions.first()).map(|(id, _)| (*id).to_owned());
        }
        let of = self.kinds(kinds);
        if !of.iter().any(|(id, ..)| Some(*id) == self.kind.as_deref()) {
            let phone = of.iter().find(|(_, _, family)| matches!(*family, "iPhone" | "phone"));
            self.kind = phone.or(of.first()).map(|(id, ..)| (*id).to_owned());
        }
        let name = of.iter().find(|(id, ..)| Some(*id) == self.kind.as_deref()).map(|(_, name, _)| *name);
        if let Some(name) = name.filter(|_| !self.named) {
            let free = |name: &str| !taken.iter().any(|one| one.eq_ignore_ascii_case(name));
            let name = if free(name) { name.to_owned() } else { (2..).map(|n| format!("{name} {n}")).find(|name| free(name)).unwrap_or_default() };
            self.name = TextField::new(name, true);
        }
    }
}

impl Devices {
    /// What a list holds, and how high each of its lines is, in pixels.
    fn lines(&self, width: i32, scale: f64) -> Vec<(Line, i32)> {
        let px = |n: f64| (n * scale).round() as i32;
        let note = |words: &str| {
            let rows = crate::app::question::filled(words, Style::Note, f64::from(width) / scale - 16.).len();
            (Line::Note(words.to_owned()), px(17.) * rows as i32 + px(10.))
        };
        let caption = |words: &'static str, new: Option<System>| (Line::Caption(words, new), px(32.));
        let mut lines = Vec::new();
        if let Page::Apps(apps) = &self.page {
            let Some(Ok(list)) = &apps.list else { return lines };
            let rows = |systems: bool| list.iter().filter(move |app| app.systems == systems).map(|app| (Line::App(app.clone()), px(ROW)));
            lines.push(caption("Installed", None));
            if list.iter().all(|app| app.systems) {
                lines.push(note("Nothing was installed on it yet. Drop an app on its screen, or choose Install an App in More."));
            }
            lines.extend(rows(false));
            lines.push(caption("Came with the system", None));
            lines.extend(rows(true));
            return lines;
        }
        let rows = |all: Vec<&Device>| all.into_iter().map(|one| (Line::Device(one.id.clone()), px(ROW))).collect::<Vec<_>>();
        let running: Vec<&Device> = self.side.list.iter().filter(|one| one.state != State::Off).collect();
        if !running.is_empty() {
            lines.push(caption("Running", None));
            lines.extend(rows(running));
        }
        for (system, words, able) in [(System::Ios, "iOS", &self.side.ios), (System::Android, "Android", &self.side.android)] {
            let mut off: Vec<&Device> = self.side.list.iter().filter(|one| one.system == system && one.state == State::Off).collect();
            // The ones used last are those that are looked for.
            off.sort_by(|a, b| b.last.cmp(&a.last).then_with(|| a.name.cmp(&b.name)));
            if !able.able && able.why.is_empty() && off.is_empty() {
                continue;
            }
            lines.push(caption(words, able.able.then_some(system)));
            if !able.able && !able.why.is_empty() {
                lines.push(note(&able.why));
            } else if off.is_empty() && !self.side.list.iter().any(|one| one.system == system) {
                lines.push(note("There is none yet. New makes one."));
            }
            lines.extend(rows(off));
        }
        lines
    }

    /// Where a list stands under the head.
    fn list_area(&self, panel: Rect, scale: f64) -> Rect {
        let px = |n: f64| (n * scale).round() as i32;
        let top = panel.y + px(if matches!(self.page, Page::Apps(_)) { 66. } else { 38. });
        Rect { x: panel.x + px(6.), y: top, width: panel.width - px(12.), height: (panel.y + panel.height - top).max(0) }
    }

    fn placed(&self, panel: Rect, scale: f64) -> (Rect, Vec<(Line, Rect)>, i32) {
        let area = self.list_area(panel, scale);
        let lines = self.lines(area.width, scale);
        let high: i32 = lines.iter().map(|(_, high)| high).sum();
        let mut y = area.y - crate::between(self.offset.round() as i32, 0, (high - area.height).max(0));
        let placed = lines
            .into_iter()
            .map(|(line, height)| {
                let r = Rect { y, height, ..area };
                y += height;
                (line, r)
            })
            .collect();
        (area, placed, high)
    }

    /// Scrolls the list: whether it can.
    pub(super) fn scrolls(&mut self, panel: Rect, scale: f64, by: f64) {
        let area = self.list_area(panel, scale);
        let high: i32 = self.lines(area.width, scale).iter().map(|(_, high)| high).sum();
        self.offset = crate::between(self.offset - by, 0., f64::from((high - area.height).max(0)));
    }

    /// The way back, and what the page of the apps is called.
    fn back(&self, panel: Rect, scale: f64) -> Rect {
        let px = |n: f64| (n * scale).round() as i32;
        Rect { x: panel.x + px(8.), y: panel.y + px(38.), width: px(72.), height: px(24.) }
    }

    fn more_of(row: Rect, scale: f64) -> Rect {
        let px = |n: f64| (n * scale).round() as i32;
        Rect { x: row.x + row.width - px(6. + 26.), y: row.y + (row.height - px(26.)) / 2, width: px(26.), height: px(26.) }
    }

    fn new_of(caption: Rect, scale: f64) -> Rect {
        let px = |n: f64| (n * scale).round() as i32;
        let width = look::small_wide("New", scale) + px(14.);
        Rect { x: caption.x + caption.width - px(4.) - width, y: caption.y + caption.height - px(26.), width, height: px(22.) }
    }

    fn again(&self, panel: Rect, scale: f64) -> Option<Rect> {
        self.side.failed.as_ref().filter(|_| !self.side.known).and_then(|why| look::empty_at(self.list_area(panel, scale), why, Some("Try Again"), scale).button)
    }

    pub(super) fn page_parts(&self, panel: Rect, scale: f64) -> Vec<(Act, Rect)> {
        if let Page::New(_) = &self.page {
            let l = form(panel, scale);
            return vec![(Act::Kind, l.kind.1), (Act::Version, l.version.1), (Act::Field(0), l.name.1), (Act::Accept, l.accept), (Act::Cancel, l.cancel)];
        }
        let mut parts = Vec::new();
        if let Page::Apps(_) = &self.page {
            parts.push((Act::Back, self.back(panel, scale)));
        } else if let Some(r) = self.again(panel, scale) {
            return vec![(Act::Main(Main::Again), r)];
        }
        let (area, lines, _) = self.placed(panel, scale);
        for (line, r) in lines {
            let seen = r.within(area);
            if seen.height <= 0 {
                continue;
            }
            match line {
                Line::Caption(_, Some(system)) => parts.push((Act::New(system), Self::new_of(r, scale).within(area))),
                Line::Device(id) => parts.extend([(Act::RowMore(id.clone()), Self::more_of(r, scale).within(area)), (Act::Row(id), seen)]),
                Line::App(app) => parts.extend([(Act::AppMore(app.id.clone()), Self::more_of(r, scale).within(area)), (Act::App(app.id), seen)]),
                Line::Caption(..) | Line::Note(_) => {}
            }
        }
        parts
    }

    /// Draws the page: where its cursor is, if something is typed there.
    pub(super) fn draw_page(&self, panel: Rect, bar: &Bar, p: &mut Paint<'_, '_>, theme: &Theme) -> Option<Rect> {
        let c = &theme.chrome;
        let scale = p.scale;
        if let Page::New(new) = &self.page {
            return self.draw_new(new, panel, bar, p, theme);
        }
        if let Page::Apps(apps) = &self.page {
            let r = self.back(panel, scale);
            let lit = look::lit(r, self.hover == Some(Act::Back));
            if lit {
                p.fill(r, 6., c.hover);
            }
            let ink = if lit { c.label } else { c.secondary };
            p.sized(Rect { x: r.x + p.px(4.), width: p.px(14.), ..r }, Icon::Left, 14., ink);
            p.text(Rect { x: r.x + p.px(22.), width: r.width - p.px(26.), ..r }, "Screen", Style::Entry, Align::Start, ink);
            let name = self.side.device(&apps.device).map_or_else(String::new, |one| format!("Apps on {}", one.name));
            p.text(Rect { x: r.x + r.width + p.px(8.), width: panel.x + panel.width - r.x - r.width - p.px(20.), ..r }, &name, Style::Heading, Align::End, c.label);
            let (icon, words, failed) = match &apps.list {
                None => (Icon::Handset, "Looking what is on it…", false),
                Some(Err(why)) => (Icon::Problem, why.as_str(), true),
                Some(Ok(_)) => return self.draw_lines(panel, bar, p, theme),
            };
            look::empty(p, self.list_area(panel, scale), icon, words, failed, None, theme);
            return None;
        }
        if !self.side.known {
            let area = self.list_area(panel, scale);
            match &self.side.failed {
                Some(why) => {
                    let again = look::State::hover(self.hover == Some(Act::Main(Main::Again)));
                    look::empty(p, area, Icon::Problem, why, true, Some(("Try Again", again)), theme);
                }
                None => drop(look::empty(p, area, Icon::Handset, "Looking for simulators and emulators…", false, None, theme)),
            }
            return None;
        }
        if self.side.list.is_empty() && !self.side.ios.able && !self.side.android.able && self.side.ios.why.is_empty() && self.side.android.why.is_empty() {
            look::empty(p, self.list_area(panel, scale), Icon::Handset, "This computer has neither Xcode nor the Android SDK.", false, None, theme);
            return None;
        }
        self.draw_lines(panel, bar, p, theme)
    }

    fn draw_lines(&self, panel: Rect, bar: &Bar, p: &mut Paint<'_, '_>, theme: &Theme) -> Option<Rect> {
        let c = &theme.chrome;
        let scale = p.scale;
        let (area, lines, high) = self.placed(panel, scale);
        p.marks.push(Mark::Clip(Some(area)));
        for (line, r) in lines.iter().filter(|(_, r)| r.within(area).height > 0) {
            match line {
                Line::Caption(words, new) => {
                    p.text(Rect { x: r.x + p.px(8.), y: r.y + r.height - p.px(24.), height: p.px(20.), ..*r }, words, Style::Note, Align::Start, c.tertiary);
                    if let Some(system) = new {
                        let at = Self::new_of(*r, scale);
                        let lit = look::lit(at, self.hover == Some(Act::New(*system)));
                        if lit {
                            p.fill(at, 6., c.hover);
                        }
                        let ink = if lit { c.label } else { c.secondary };
                        p.sized(Rect { x: at.x + p.px(7.), width: p.px(12.), ..at }, Icon::Plus, 12., ink);
                        p.text(Rect { x: at.x + p.px(22.), width: at.width - p.px(22.), ..at }, "New", Style::Note, Align::Start, ink);
                    }
                }
                Line::Note(words) => {
                    let inner = p.inset(*r, 8., 2.);
                    for (n, range) in crate::app::question::filled(words, Style::Note, f64::from(inner.width) / scale).into_iter().enumerate() {
                        p.text(Rect { y: inner.y + n as i32 * p.px(17.), height: p.px(17.), ..inner }, &words[range], Style::Note, Align::Start, c.secondary);
                    }
                }
                Line::Device(id) => {
                    let Some(one) = self.side.device(id) else { continue };
                    let more = self.hover == Some(Act::RowMore(id.clone()));
                    let lit = more || self.hover == Some(Act::Row(id.clone())) || look::opened(Self::more_of(*r, scale));
                    let does = if one.broken.is_some() { "" } else if one.state == State::Off { "Start" } else { "Show" };
                    let told = facts(one);
                    let told: Cow<'_, str> = match one.state {
                        State::Starting => format!("{told} · starting").into(),
                        State::Stopping => format!("{told} · shutting down").into(),
                        _ if one.broken.is_some() => format!("{told} · cannot start").into(),
                        _ => told,
                    };
                    let (icon, _) = self.sign_of(one, bar, c.secondary, theme);
                    self.draw_row(*r, icon, &one.name, &told, lit.then_some(does), more, p, theme);
                }
                Line::App(app) => {
                    let more = self.hover == Some(Act::AppMore(app.id.clone()));
                    let lit = more || self.hover == Some(Act::App(app.id.clone())) || look::opened(Self::more_of(*r, scale));
                    self.draw_row(*r, Icon::App, &app.name, if app.id == app.name { "" } else { &app.id }, lit.then_some("Open"), more, p, theme);
                }
            }
        }
        p.marks.push(Mark::Clip(None));
        if high > area.height && area.height > 0 {
            let height = (area.height * area.height / high).max(p.px(18.));
            let y = ((area.height - height) as f64 * self.offset / f64::from(high - area.height)) as i32;
            p.fill(Rect { x: panel.x + panel.width - p.px(5.), y: area.y + y.min(area.height - height), width: p.px(3.), height }, 1.5, tint(c.secondary, 95));
        }
        None
    }

    /// A row: what it is, and while the pointer is on it what a press does.
    #[allow(clippy::too_many_arguments)]
    fn draw_row(&self, r: Rect, icon: Icon, name: &str, told: &str, lit: Option<&str>, more: bool, p: &mut Paint<'_, '_>, theme: &Theme) {
        let c = &theme.chrome;
        if lit.is_some() {
            p.fill(p.inset(r, 0., 1.), 7., c.hover);
        }
        p.sized(Rect { x: r.x + p.px(8.), width: p.px(22.), ..r }, icon, 20., if lit.is_some() { c.label } else { c.secondary });
        let mut end = r.x + r.width - p.px(8.);
        if let Some(does) = lit {
            let at = Self::more_of(r, p.scale);
            if more || look::opened(at) {
                p.fill(at, 6., c.focus);
            }
            p.icon(at, Icon::More, c.label);
            end = at.x - p.px(6.);
            if !does.is_empty() {
                let words = wide(Style::Note, does, p.scale);
                p.text(Rect { x: end - words, width: words, ..r }, does, Style::Note, Align::Start, c.label);
                end -= words + p.px(8.);
            }
        }
        let words = Rect { x: r.x + p.px(38.), width: (end - r.x - p.px(38.)).max(0), ..r };
        if told.is_empty() {
            p.text(words, name, Style::Entry, Align::Start, c.label);
            return;
        }
        p.text(Rect { y: r.y + p.px(5.), height: p.px(17.), ..words }, name, Style::Entry, Align::Start, c.label);
        p.text(Rect { y: r.y + p.px(21.), height: p.px(16.), ..words }, told, Style::Note, Align::Start, c.tertiary);
    }

    fn draw_new(&self, new: &New, panel: Rect, bar: &Bar, p: &mut Paint<'_, '_>, theme: &Theme) -> Option<Rect> {
        let c = &theme.chrome;
        let l = form(panel, p.scale);
        p.text(l.title, if new.system == System::Ios { "New Simulator" } else { "New Emulator" }, Style::Headline, Align::Start, c.label);
        let kinds = self.kinds.as_ref();
        if let Some(Err(why)) = kinds {
            look::empty(p, self.list_area(panel, p.scale), Icon::Problem, why, true, None, theme);
            return None;
        }
        let (versions, of) = (new.versions(kinds), new.kinds(kinds));
        let waits = kinds.is_none();
        let value = |found: Option<&str>| found.map_or(if waits { "Looking…".to_owned() } else { "None".to_owned() }, str::to_owned);
        let kind = value(of.iter().find(|(id, ..)| Some(*id) == new.kind.as_deref()).map(|(_, name, _)| *name));
        let version = value(versions.iter().find(|(id, _)| Some(*id) == new.version.as_deref()).map(|(_, name)| *name));
        for (words, (said, r), value, act) in [("Device", l.kind, &kind, Act::Kind), ("System", l.version, &version, Act::Version)] {
            p.text(said, words, Style::Note, Align::Start, c.secondary);
            look::select(p, r, value, look::State::hover(self.hover.as_ref() == Some(&act)).off(waits || new.busy), theme);
        }
        p.text(l.name.0, "Name", Style::Note, Align::Start, c.secondary);
        let on = self.keys == Keys::Field;
        look::field(p, l.name.1, look::State::hover(self.hover == Some(Act::Field(0))).focused(on), theme);
        let caret = new.name.paint_in(Style::Quiet, p, theme, forms::words_in(l.name.1, p.scale), on, "Name");
        look::button(p, l.cancel, "Cancel", None, look::Kind::Plain, look::State::hover(self.hover == Some(Act::Cancel)), theme);
        let icon = new.busy.then_some(Icon::Spinner(bar.step()));
        let ready = !new.busy && new.kind.is_some() && !new.name.value.trim().is_empty();
        look::button(p, l.accept, if new.busy { "" } else { "Create and Start" }, icon, look::Kind::Main, look::State::hover(self.hover == Some(Act::Accept)).off(!ready), theme);
        if let Some(why) = &new.failed {
            for (n, range) in crate::app::question::filled(why, Style::Note, f64::from(l.note.width) / p.scale).into_iter().enumerate() {
                p.text(Rect { y: l.note.y + n as i32 * p.px(17.), ..l.note }, &why[range], Style::Note, Align::Start, theme.status_label("error"));
            }
        }
        caret
    }

    /// Where the words of the new device's name are.
    pub(super) fn name_words(panel: Rect, scale: f64) -> Rect {
        forms::words_in(form(panel, scale).name.1, scale)
    }

    pub(super) fn describe_page(&self, panel: Rect, scale: f64, rows: &mut String) {
        let page = match &self.page {
            Page::Screen | Page::All => "all",
            Page::New(_) => "new",
            Page::Apps(_) => "apps",
        };
        let _ = writeln!(rows, "devices page {} {page}{}", self.list_area(panel, scale), if self.side.known { "" } else { " unknown" });
        for (act, r) in self.page_parts(panel, scale) {
            let words = match &act {
                Act::Row(id) => self.side.device(id).map_or_else(|| id.clone(), |one| format!("row {} {} {}", one.id, one.state.word(), one.name)),
                Act::RowMore(id) => format!("row-more {id}"),
                Act::App(id) => format!("app {id}"),
                Act::AppMore(id) => format!("app-more {id}"),
                Act::New(system) => format!("new {}", system.word()),
                Act::Accept => "accept".into(),
                Act::Cancel => "cancel".into(),
                Act::Kind => "kind".into(),
                Act::Version => "version".into(),
                Act::Field(at) => format!("field {at}"),
                Act::Back => "back".into(),
                Act::Main(_) => "main".into(),
                _ => continue,
            };
            let _ = writeln!(rows, "devices part {r} {words}");
        }
        if let Page::New(new) = &self.page
            && let Some(why) = &new.failed
        {
            let _ = writeln!(rows, "devices new-failed {} {why}", form(panel, scale).note);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_device_begins_as_the_newest_phone_with_a_name_that_is_free() {
        let kinds = J::parse(
            r#"{"ios":[{"id":"r.watchOS-27-2","name":"watchOS 27.2","kinds":[{"id":"w","name":"Watch","family":"Apple Watch"}]},
                {"id":"r.iOS-27-2","name":"iOS 27.2","kinds":[{"id":"p","name":"iPad","family":"iPad"},{"id":"i","name":"iPhone 17","family":"iPhone"},{"id":"d","name":"iPhone Duo","family":"iPhone","system":"r.duo"}]}],"android":[]}"#,
        )
        .unwrap();
        let kinds = Some(Ok(kinds));
        let mut new = New { system: System::Ios, version: None, kind: None, name: TextField::default(), named: false, busy: false, failed: None };
        new.settles(kinds.as_ref(), &["iPhone 17".into()]);
        assert_eq!((new.version.as_deref(), new.kind.as_deref(), new.name.value.as_str()), (Some("r.iOS-27-2"), Some("i"), "iPhone 17 2"));
        assert_eq!(new.runs(kinds.as_ref()), Some("r.iOS-27-2"));
        new.kind = Some("d".into());
        assert_eq!(new.runs(kinds.as_ref()), Some("r.duo"), "a part of its own");
        // Another system has other kinds; a name of the person's stays.
        (new.version, new.named) = (Some("r.watchOS-27-2".into()), true);
        new.settles(kinds.as_ref(), &[]);
        assert_eq!((new.kind.as_deref(), new.name.value.as_str()), (Some("w"), "iPhone 17 2"));
    }
}

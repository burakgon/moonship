//! The sheet of the look: every control in every state, a menu with its
//! sub-menu, a menu of choices that need saying, a dialog, a toast, a
//! tooltip, a page of settings, and the pieces every page is built of (a
//! head, a row of tools, notices in each tone), drawn over the whole window by the
//! window's `look-sheet` word, so the look can be judged in one picture
//! beside the peers' and the drawing's. Reached only through the seam.
use super::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    look::{self, Kind, State, Toast},
    page::{self, Bit, Button, Head, Lit, Main, Notice, Question, Search, Select, Tab, Tone},
    popup::{Anchor, Layout, Line, Popup, Row, What, draw_lines},
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::{DARK, LIGHT, OLED, SLATE, Theme, scale},
};

/// The look a sheet is drawn in, by the word that names it.
pub fn theme(word: &str) -> Option<Theme> {
    Some(match word {
        "dark" => DARK,
        "light" => LIGHT,
        "oled" => OLED,
        "slate" => SLATE,
        _ => return None,
    })
}

fn row(icon: Option<Icon>, title: &str, key: &str) -> Line {
    Line::Row(Row { icon, title: title.into(), key: key.into(), what: Some(What::Command(0)), ..Row::default() })
}

/// The menu of a row of the list, as the drawing has it.
fn row_menu() -> Vec<Line> {
    let snooze = vec![
        row(None, "In an Hour", "05:10"),
        row(None, "This Evening", "19:00"),
        row(None, "Tomorrow", "Sun 09:00"),
        row(None, "Next Week", "Mon 09:00"),
        Line::Rule,
        row(None, "Pick a Time…", ""),
    ];
    vec![
        Line::Caption("orbit · skip-idle-frames".into()),
        row(Some(Icon::Pencil), "Rename…", ""),
        row(Some(Icon::Pin), "Pin to Top", ""),
        row(Some(Icon::Complete), "Mark as Done", "⌘D"),
        Line::Row(Row { icon: Some(Icon::Clock), title: "Snooze".into(), sub: snooze, ..Row::default() }),
        row(Some(Icon::Muted), "Mute", ""),
        Line::Rule,
        Line::Row(Row { icon: Some(Icon::OpenOut), title: "Open In".into(), sub: vec![row(None, "Finder", "")], ..Row::default() }),
        row(Some(Icon::Copy), "Copy Path", "⌥⌘C"),
        Line::Rule,
        row(Some(Icon::Archive), "Archive", ""),
        Line::Row(Row { icon: Some(Icon::Trash), title: "Delete…".into(), key: "⌘⌫".into(), danger: true, what: Some(What::Command(0)), ..Row::default() }),
    ]
}

/// A menu of choices that need saying: two lines each, a tick on the one
/// that holds.
fn place_menu() -> Vec<Line> {
    let choice = |title: &str, line: &str, tick: bool| Line::Row(Row { title: title.into(), line: line.into(), tick, what: Some(What::Command(0)), ..Row::default() });
    vec![
        choice("New branch from main", "A folder of its own for this work. orbit's own folder stays as it is.", true),
        choice("Another branch…", "A new branch from a branch other than main, in a folder of its own.", false),
        Line::Rule,
        choice("orbit's own folder", "No new branch. The work happens in ~/Developer/orbit, on main.", false),
    ]
}

/// What the sheet lists under a caption, which the first may lack.
type Captioned<'a, T> = (Option<&'a str>, &'a [T]);
/// A group of the sheet: its title, and its rows.
type Titled<'a, T> = (&'a str, &'a [T]);

/// What a page of settings shows in the sheet.
enum Control {
    Segments(&'static [&'static str], usize),
    Select(&'static str),
    Stepper(&'static str),
    Switch(bool),
}

/// Draws the sheet over the whole window.
pub fn draw(size: (usize, usize), scale_: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
    let c = &theme.chrome;
    let mut p = Paint { marks, scale: scale_ };
    let px = |n: f64| (n * scale_).round() as i32;
    p.fill(Rect { x: 0, y: 0, width: size.0 as i32, height: size.1 as i32 }, 0., tint(theme.plane(0), 0xff));
    let name = match theme.name {
        "dark" => "Dark",
        "slate" => "Slate",
        "light" => "Light",
        _ => "OLED",
    };
    p.text(Rect { x: px(24.), y: px(6.), width: px(600.), height: px(22.) }, &format!("The look of 0.29 · {name}"), Style::Caption, Align::Start, c.tertiary);

    // A page of settings, as the window will show it.
    let page = Rect { x: px(24.), y: px(30.), width: px(860.), height: px(560.) };
    settings(&mut p, page, theme);

    // The row's menu with Snooze's sub-menu open, and a menu of choices.
    let menu = Popup::new(row_menu(), Anchor::At(px(908.), px(30.)));
    let layout = menu.lay_out(size, scale_);
    draw_lines(&mut p, &layout, &menu.lines, Some(4), theme);
    if let (Some(Line::Row(snooze)), Some(&at)) = (menu.lines.get(4), layout.lines.get(4)) {
        let sub = Popup::new(snooze.sub.clone(), Anchor::Beside(Rect { x: layout.rect.x, width: layout.rect.width, ..at }));
        let sub_layout = sub.lay_out(size, scale_);
        draw_lines(&mut p, &sub_layout, &sub.lines, Some(0), theme);
    }
    let place = Popup::new(place_menu(), Anchor::At(px(908.), layout.rect.y + layout.rect.height + px(16.)));
    let place_layout: Layout = place.lay_out(size, scale_);
    draw_lines(&mut p, &place_layout, &place.lines, Some(0), theme);

    // The controls, each in its states.
    controls(&mut p, Rect { x: px(24.), y: page.y + page.height + px(18.), width: px(860.), height: size.1 as i32 - page.y - page.height - px(24.) }, size, theme);

    // The pieces of a page, under the controls and beside them.
    let pieces_top = page.y + page.height + px(18. + 5. * 34. + 28. + 12. + 38. + 16.);
    let left = Rect { x: px(24.), y: pieces_top, width: px(860.), height: size.1 as i32 - pieces_top - px(24.) };
    let right = Rect { x: px(908.), y: pieces_top, width: size.0 as i32 - px(908. + 24.), height: left.height };
    pieces(&mut p, left, right, theme);

    // A dialog over the window it dims.
    let dim_top = place_layout.rect.y + place_layout.rect.height + px(16.);
    // Clear of the row of main and red buttons, which reaches under it.
    let dim = Rect { x: px(948.), y: dim_top, width: size.0 as i32 - px(948. + 24.), height: pieces_top - dim_top - px(16.) };
    p.fill(dim, scale::MENU, theme.scrim());
    let dialog = Rect { x: dim.x + (dim.width - px(420.)) / 2, y: dim.y + (dim.height - px(150.)) / 2, width: px(420.), height: px(150.) };
    dialog_face(&mut p, dialog, theme);
}

/// A dialog that asks before something is destroyed.
fn dialog_face(p: &mut Paint<'_, '_>, r: Rect, theme: &Theme) {
    let c = &theme.chrome;
    let scale_ = p.scale;
    let px = move |n: f64| (n * scale_).round() as i32;
    look::float(p, r, look::Float::Dialog, theme);
    let inner = Rect { x: r.x + px(18.), y: r.y + px(18.), width: r.width - px(36.), height: px(20.) };
    p.text(inner, "Delete skip-idle-frames?", Style::Headline, Align::Start, c.label);
    let lines = ["Its 3 uncommitted files are stashed and its branch is kept,", "so nothing of the work is lost."];
    for (i, line) in lines.iter().enumerate() {
        let at = Rect { y: inner.y + px(28. + 18. * i as f64), height: px(18.), ..inner };
        p.text(at, line, Style::Quiet, Align::Start, c.secondary);
    }
    let high = px(scale::CONTROL_HIGH);
    let y = r.y + r.height - px(14.) - high;
    let delete_w = look::button_wide("Delete", false, p.scale);
    let delete = Rect { x: r.x + r.width - px(18.) - delete_w, y, width: delete_w, height: high };
    let cancel_w = look::button_wide("Cancel", false, p.scale);
    let cancel = Rect { x: delete.x - px(8.) - cancel_w, y, width: cancel_w, height: high };
    look::button(p, cancel, "Cancel", None, Kind::Plain, State::REST, theme);
    look::button(p, delete, "Delete", None, Kind::Danger, State::REST.focused(true), theme);
}

fn settings(p: &mut Paint<'_, '_>, page: Rect, theme: &Theme) {
    let c = &theme.chrome;
    let scale_ = p.scale;
    let px = move |n: f64| (n * scale_).round() as i32;
    p.fill(page, scale::GROUP, tint(theme.plane(0), 0xff));
    // The list of sections, on the first plane.
    let nav = Rect { width: px(232.), ..page };
    p.marks.push(Mark::Clip(Some(page)));
    p.fill(Rect { width: nav.width + px(12.), ..nav }, scale::GROUP, tint(theme.plane(1), 0xff));
    p.fill(Rect { x: nav.x + nav.width, y: nav.y, width: px(12.), height: nav.height }, 0., tint(theme.plane(0), 0xff));
    p.fill(Rect { x: nav.x + nav.width, y: nav.y, width: px(1.).max(1), height: nav.height }, 0., theme.edge());
    p.marks.push(Mark::Clip(None));
    look::edge(p, page, scale::GROUP, theme.edge());
    let search = Rect { x: nav.x + px(12.), y: nav.y + px(12.), width: nav.width - px(24.), height: px(30.) };
    look::search(p, search, "Search settings", false, "/", State::REST, theme);
    let sections: [Captioned<'_, (Icon, &str)>; 4] = [
        (None, &[(Icon::Settings, "General"), (Icon::Palette, "Appearance"), (Icon::Prompt, "Terminal"), (Icon::Chat, "Chat")]),
        (Some("Agents"), &[(Icon::User, "Profiles"), (Icon::Keyboard, "Shortcuts"), (Icon::Bell, "Notifications"), (Icon::Mic, "Voice")]),
        (Some("Code"), &[(Icon::Folder, "Projects"), (Icon::Branch, "Git and Pull Requests"), (Icon::Browser, "Browser"), (Icon::Clock, "Scheduled Tasks")]),
        (Some("Devices"), &[(Icon::Computers, "Computers and Phones"), (Icon::Info, "About")]),
    ];
    let mut y = search.y + search.height + px(10.);
    for (caption, items) in sections {
        if let Some(caption) = caption {
            p.text(Rect { x: nav.x + px(20.), y: y + px(8.), width: nav.width - px(40.), height: px(20.) }, caption, Style::Caption, Align::Start, c.tertiary);
            y += px(28.);
        }
        for &(icon, name) in items {
            let r = Rect { x: nav.x + px(8.), y, width: nav.width - px(16.), height: px(28.) };
            let on = name == "Appearance";
            if on {
                p.fill(r, scale::HIGHLIGHT, theme.over());
            }
            let ink = if on { c.label } else { c.secondary };
            p.sized(Rect { x: r.x + px(10.), width: px(15.), ..r }, icon, 15., ink);
            p.text(Rect { x: r.x + px(34.), width: r.width - px(40.), ..r }, name, Style::Quiet, Align::Start, ink);
            y += px(28.);
        }
    }
    // The section shown: where it is, its groups.
    let right = Rect { x: nav.x + nav.width + px(1.), width: page.width - nav.width - px(1.), ..page };
    let crumb = Rect { height: px(46.), ..right };
    let crumb_text = Rect { x: crumb.x + px(22.), width: px(300.), ..crumb };
    let settings_w = (Style::Quiet.wide("Settings") * p.scale).ceil() as i32;
    p.text(crumb_text, "Settings", Style::Quiet, Align::Start, c.secondary);
    p.text(Rect { x: crumb_text.x + settings_w + px(8.), width: px(10.), ..crumb_text }, "/", Style::Quiet, Align::Start, c.tertiary);
    p.text(Rect { x: crumb_text.x + settings_w + px(22.), width: px(200.), ..crumb_text }, "Appearance", Style::Heading, Align::Start, c.label);
    look::caps(p, crumb.x + crumb.width - px(22.), crumb.y + crumb.height / 2, &["Esc"], theme);
    p.fill(Rect { x: right.x, y: crumb.y + crumb.height, width: right.width, height: px(1.).max(1) }, 0., theme.edge());
    let column = Rect { x: right.x + px(22.), y: crumb.y + crumb.height + px(22.), width: (right.width - px(44.)).min(px(720.)), height: 0 };
    let groups: [Titled<'_, (&str, &str, Control)>; 3] = [
        (
            "Theme",
            &[
                ("Theme", "Auto follows the system's light and dark.", Control::Segments(&["Auto", "Light", "Dark"], 0)),
                ("When light", "", Control::Select("Light")),
                ("When dark", "OLED is true black, for screens that switch pixels off.", Control::Select("OLED")),
            ],
        ),
        (
            "Text",
            &[
                ("Terminal font", "", Control::Select("SF Mono")),
                ("Terminal text size", "", Control::Stepper("13")),
                ("Interface size", "The list, the tabs and the menus.", Control::Segments(&["Small", "Default", "Large"], 1)),
            ],
        ),
        ("Window", &[("Bar at the bottom", "What each plan has left, running servers and agent updates.", Control::Switch(true))]),
    ];
    let mut y = column.y;
    for (title, rows) in groups {
        p.text(Rect { x: column.x + px(2.), y, width: column.width, height: px(20.) }, title, Style::Headline, Align::Start, c.label);
        y += px(28.);
        let row_high = px(50.);
        let group = Rect { x: column.x, y, width: column.width, height: row_high * rows.len() as i32 };
        look::group(p, group, theme);
        for (i, (name, line, control)) in rows.iter().enumerate() {
            let r = Rect { x: group.x, y: group.y + row_high * i as i32, width: group.width, height: row_high };
            if i > 0 {
                look::row_rule(p, r.x, r.y, r.width, theme);
            }
            let control_wide = match control {
                Control::Segments(words, _) => look::segments(words, 0, 0, p.scale).0.width,
                Control::Select(value) => look::select_wide(value, p.scale).max(px(120.)),
                Control::Stepper(_) => px(90.),
                Control::Switch(_) => px(scale::SWITCH.0),
            };
            let words = Rect { x: r.x + px(14.), width: r.width - px(14. + 14. + 16.) - control_wide, ..r };
            if line.is_empty() {
                p.text(words, name, Style::Title, Align::Start, c.label);
            } else {
                p.text(Rect { y: r.y + px(8.), height: px(18.), ..words }, name, Style::Title, Align::Start, c.label);
                p.text(Rect { y: r.y + px(25.), height: px(17.), ..words }, line, Style::Message, Align::Start, c.secondary);
            }
            let end = r.x + r.width - px(14.);
            let mid = r.y + r.height / 2;
            match control {
                Control::Segments(words, chosen) => {
                    let (whole, each) = look::segments(words, end, mid, p.scale);
                    look::segmented(p, whole, &each, words, Some(*chosen), None, State::REST, theme);
                }
                Control::Select(value) => {
                    let w = look::select_wide(value, p.scale).max(px(120.));
                    let high = px(scale::CONTROL_HIGH);
                    look::select(p, Rect { x: end - w, y: mid - high / 2, width: w, height: high }, value, State::REST, theme);
                }
                Control::Stepper(value) => {
                    let at = look::stepper_at(end, mid, p.scale);
                    look::stepper(p, at, value, None, State::REST, theme);
                }
                Control::Switch(on) => {
                    let at = look::switch_at(end, mid, p.scale);
                    look::switch(p, at, *on, State::REST, theme);
                }
            }
        }
        y = group.y + group.height + px(22.);
    }
}

fn controls(p: &mut Paint<'_, '_>, area: Rect, size: (usize, usize), theme: &Theme) {
    let c = &theme.chrome;
    let scale_ = p.scale;
    let px = move |n: f64| (n * scale_).round() as i32;
    let high = px(scale::CONTROL_HIGH);
    let step = px(34.);
    let label_w = px(150.);
    let mut y = area.y;
    let label = |p: &mut Paint<'_, '_>, y: i32, words: &str| {
        p.text(Rect { x: area.x, y, width: label_w, height: high }, words, Style::Quiet, Align::Start, c.secondary);
    };
    // Buttons in their four states, and with the keys.
    label(p, y, "Buttons");
    let mut x = area.x + label_w;
    for (words, state) in [
        ("Open Agents", State::REST),
        ("Under the pointer", State::hover(true)),
        ("Pressed", State { pressed: true, hover: true, ..State::REST }),
        ("The keys here", State::REST.focused(true)),
        ("Off", State::REST.off(true)),
    ] {
        let w = look::button_wide(words, false, p.scale);
        look::button(p, Rect { x, y, width: w, height: high }, words, None, Kind::Plain, state, theme);
        x += w + px(10.);
    }
    y += step;
    label(p, y, "Primary and red");
    let mut x = area.x + label_w;
    for (words, icon, kind, state) in [
        ("Add a Computer…", None, Kind::Primary, State::REST),
        ("Add a Computer…", None, Kind::Primary, State::hover(true)),
        ("Add a Computer…", None, Kind::Primary, State::REST.off(true)),
        ("Close Pull Request", None, Kind::DangerMain, State::REST),
        ("Delete…", Some(Icon::Trash), Kind::Danger, State::REST),
        ("Cancel", None, Kind::Quiet, State::hover(true)),
    ] {
        let w = look::button_wide(words, icon.is_some(), p.scale);
        look::button(p, Rect { x, y, width: w, height: high }, words, icon, kind, state, theme);
        x += w + px(10.);
    }
    y += step;
    label(p, y, "Selects");
    let mut x = area.x + label_w;
    let value = "Alt on U.S. keyboards";
    let w = look::select_wide(value, p.scale);
    look::select(p, Rect { x, y, width: w, height: high }, value, State::REST, theme);
    x += w + px(10.);
    let w = look::select_wide("Under the pointer", p.scale);
    look::select(p, Rect { x, y, width: w, height: high }, "Under the pointer", State::hover(true), theme);
    x += w + px(10.);
    let words = ["Chat", "Terminal"];
    let probe = look::segments(&words, 0, 0, p.scale).0;
    let (whole, each) = look::segments(&words, x + probe.width, y + high / 2, p.scale);
    look::segmented(p, whole, &each, &words, Some(1), None, State::REST, theme);
    x += whole.width + px(10.);
    let words = ["Small", "Default", "Large"];
    let probe = look::segments(&words, 0, 0, p.scale).0;
    let (whole, each) = look::segments(&words, x + probe.width, y + high / 2, p.scale);
    look::segmented(p, whole, &each, &words, Some(1), Some(2), State::REST, theme);
    y += step;
    label(p, y, "Switches and boxes");
    let mut x = area.x + label_w;
    for (on, state) in [(true, State::REST), (false, State::REST), (false, State::hover(true)), (true, State::REST.focused(true)), (true, State::REST.off(true)), (false, State::REST.off(true))] {
        let r = look::switch_at(x + px(scale::SWITCH.0), y + high / 2, p.scale);
        look::switch(p, r, on, state, theme);
        x += r.width + px(16.);
    }
    for (on, state) in [(true, State::REST), (false, State::REST), (false, State::hover(true)), (true, State::REST.off(true))] {
        let side = px(scale::CHECK);
        look::check(p, Rect { x, y: y + (high - side) / 2, width: side, height: side }, on, state, theme);
        x += side + px(14.);
    }
    y += step;
    label(p, y, "Fields");
    let mut x = area.x + label_w;
    let field = Rect { x, y, width: px(190.), height: high };
    let inner = look::field(p, field, State::REST, theme);
    p.text(inner, "Login shell", Style::Quiet, Align::Start, c.tertiary);
    x += field.width + px(10.);
    let field = Rect { x, y, width: px(190.), height: high };
    let inner = look::field(p, field, State::REST.focused(true), theme);
    p.text(inner, "/bin/zsh -l", Style::Quiet, Align::Start, c.label);
    let caret_x = inner.x + (Style::Quiet.wide("/bin/zsh -l") * p.scale).ceil() as i32 + px(1.);
    p.fill(Rect { x: caret_x, y: y + px(7.), width: px(1.5).max(1), height: high - px(14.) }, 0., tint(theme.accent(), 0xff));
    x += field.width + px(14.);
    look::search(p, Rect { x, y, width: px(220.), height: high }, "Search settings", false, "/", State::REST, theme);
    y += step;
    label(p, y, "Steppers and keys");
    let x = area.x + label_w;
    let at = look::stepper_at(x + px(90.), y + high / 2, p.scale);
    look::stepper(p, at, "13", Some(true), State::REST, theme);
    let keys = ["⌘", "⇧", "K"];
    let end = x + px(90. + 16.) + look::caps_wide(&keys, look::Cap::Row, p.scale);
    look::caps_in(p, end, y + high / 2, &keys, look::Cap::Row, theme);
    look::caps(p, end + px(16.) + look::caps_wide(&keys, look::Cap::Small, p.scale), y + high / 2, &keys, theme);
    // A tooltip under a button with an icon only, and a toast.
    let x = x + px(260.);
    let button = Rect { x, y, width: high, height: high };
    look::button(p, button, "", None, Kind::Quiet, State::hover(true), theme);
    p.sized(button, Icon::Plus, 15., c.label);
    look::tooltip(p, size, button, "New Terminal", "⌘T", theme);
    let toast = Toast { icon: Some((Icon::Complete, theme.status_label("done"))), words: "Marked as done", action: Some("Undo") };
    let w = look::toast_wide(&toast, p.scale);
    let r = Rect { x: area.x + area.width - w, y: y + high + px(12.), width: w, height: px(38.) };
    look::toast(p, r, &toast, false, theme);
}

/// The pieces every page is built of: at the left, a page in the middle
/// with its head of two lines, its row of tabs and selects (those without
/// room in "Filters"), a band and a head of one line; at the right, a head
/// that asks, and a notice in each tone as the chat has them.
fn pieces(p: &mut Paint<'_, '_>, left: Rect, right: Rect, theme: &Theme) {
    let scale_ = p.scale;
    let px = move |n: f64| (n * scale_).round() as i32;
    let say = &mut page::quiet;
    look::middle(p, left, theme);
    let mut y = left.y;
    let green = theme.status_label("done");
    let state = [
        Bit::new("ms/skip-idle-frames into main").icon(Icon::Branch, Tone::Plain).mono().short(),
        Bit::new("1 of 3 checks failed").icon(Icon::Problem, Tone::Bad),
        Bit::new("Changes asked for by sam").tail(),
        Bit::new("by dev · updated 6h ago").tail(),
    ];
    let plain = [Button::icon(Icon::Browser, "Open on GitHub")];
    let pr = Head {
        tile: Some((Icon::PullRequest, green)),
        name: "Skip the frames nothing changed in",
        number: Some("#128"),
        tag: Some(("Open", green)),
        state: &state,
        second: true,
        plain: &plain,
        main: Some(Main { words: "Ask an Agent to Fix the Checks", arrow: true, ..Main::default() }),
        more: true,
        rule: true,
        ..Head::default()
    };
    let r = Rect { x: left.x, y, width: left.width, height: px(pr.high()) };
    let laid = page::head_at(r, &pr, scale_);
    page::head(p, &laid, &pr, Lit::hover(Some(page::Part::Main)), theme, say);
    y += r.height;
    let tabs = [
        Tab { words: "Needs You", count: Some(3), bad: false },
        Tab { words: "Open", count: Some(8), bad: false },
        Tab { words: "Mine", count: Some(4), bad: false },
        Tab { words: "Checks", count: Some(1), bad: true },
        Tab { words: "Drafts", count: Some(1), bad: false },
        Tab { words: "Closed", count: None, bad: false },
    ];
    let selects = [Select { words: "All Projects", set: false }, Select { words: "Labels", set: true }, Select { words: "Author", set: false }, Select { words: "Merge Readiness", set: false }];
    let tools = page::Row { tabs: &tabs, chosen: Some(1), selects: &selects, link: None, end: None };
    let r = Rect { x: left.x, y, width: left.width, height: px(page::TAB_ROW) };
    let laid = page::row_at(r, &tools, scale_);
    page::row(p, &laid, &tools, Lit::hover(Some(page::Part::Tab(0))), theme, say);
    y += r.height;
    let band = Notice { tone: Tone::Warn, icon: None, words: "2 comments come from people outside the repository", buttons: &["Read Them"], boxed: false };
    let r = Rect { x: left.x, y, width: left.width, height: px(page::NOTICE) };
    page::notice(p, &page::notice_at(r, &band, scale_), &band, Lit::default(), theme, say);
    y += r.height;
    let refresh = [Button::words("Refresh")];
    let list = Head {
        name: "Pull Requests",
        state: &[Bit::new("harbor is not on GitHub"), Bit::new("Read just now").tail()],
        search: Some(Search { hint: "Filter, or label:bug author:sam", wide: 260., least: 120., ..Search::default() }),
        plain: &refresh,
        close: true,
        rule: false,
        ..Head::default()
    };
    let r = Rect { x: left.x, y: y + p.px(1.).max(1), width: left.width, height: px(list.high()) };
    p.fill(Rect { y, height: p.px(1.).max(1), ..r }, 0., theme.edge());
    let laid = page::head_at(r, &list, scale_);
    page::head(p, &laid, &list, Lit::hover(Some(page::Part::Close)), theme, say);

    // A head that asks, then the chat's notices.
    let ask = Head {
        name: "Close #128?",
        question: Some(Question { words: "It closes without merging; its branch stays.", cancel: "Cancel", go: "Close Pull Request", danger: true }),
        close: true,
        ..Head::default()
    };
    let r = Rect { height: px(ask.high()), ..right };
    look::middle(p, r, theme);
    let laid = page::head_at(r, &ask, scale_);
    page::head(p, &laid, &ask, Lit::default(), theme, say);
    let mut y = r.y + r.height + px(8.);
    for notice in [
        Notice { tone: Tone::Warn, icon: Some(Icon::Clock), words: "Claude Code's plan is used up until 12:58.", buttons: &["Continue with Work", "Go On at 12:58"], boxed: true },
        Notice { tone: Tone::Plain, icon: Some(Icon::User), words: "Claude Code is not signed in on this computer.", buttons: &["Sign In in Terminal"], boxed: true },
        Notice { tone: Tone::Bad, icon: None, words: "The last turn failed. 3 waiting, held until you say.", buttons: &["Clear All", "Resume"], boxed: true },
        Notice { tone: Tone::Good, icon: None, words: "Pushed to origin/ms/skip-idle-frames.", buttons: &[], boxed: true },
    ] {
        let r = Rect { y, height: px(page::NOTICE), ..right };
        page::notice(p, &page::notice_at(r, &notice, scale_), &notice, Lit::default(), theme, say);
        y += r.height + px(6.);
    }
}

//! The computer map is a card in the existing scene. On both desktops
//! drawing, pointer hits and the control channel use the same geometry.
use super::{
    card,
    glyphs::Style,
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::{Rgb, Theme},
};
use crate::bridge::{self, Computer};
use desktop::window::{Event, KeyKind, MouseKind, View};
use std::sync::mpsc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Add,
    Name,
    Address,
    Save,
    Edit(usize),
    Select(usize),
    Toggle(usize),
    Open(usize),
    Cancel,
    Close,
}

struct Editor {
    name: String,
    route: String,
    existing: bool,
    address: bool,
    selected: bool,
}

pub struct Map {
    hosts: Vec<Computer>,
    cursor: usize,
    edit: Option<Editor>,
    problem: String,
    pending: Option<mpsc::Receiver<Result<(), String>>>,
    refresh: Instant,
    pressed: Option<Action>,
    hover: Option<Action>,
}

impl Map {
    pub fn new(view: View) -> Self {
        let mut map = Self {
            hosts: vec![],
            cursor: 0,
            edit: None,
            problem: String::new(),
            pending: None,
            refresh: Instant::now(),
            pressed: None,
            hover: None,
        };
        map.refresh(view);
        map.cursor = map
            .hosts
            .iter()
            .position(|h| bridge::selected().is_some_and(|dest| h.name == dest.name))
            .unwrap_or(0);
        map
    }
    pub fn refresh(&mut self, view: View) {
        if let Some(job) = &self.pending {
            match job.try_recv() {
                Ok(result) => {
                    self.pending = None;
                    match result {
                        Ok(()) => {
                            self.edit = None;
                            self.problem.clear();
                        }
                        Err(reason) => self.problem = reason,
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.pending = None;
                    self.problem = "Operation interrupted".into();
                }
                _ if Instant::now() < self.refresh => return,
                _ => {}
            }
        } else if Instant::now() < self.refresh {
            return;
        }
        match bridge::computers() {
            Ok(hosts) => {
                if let Some(selected) = self
                    .hosts
                    .get(self.cursor)
                    .and_then(|old| hosts.iter().position(|h| h.name == old.name))
                {
                    self.cursor = selected;
                }
                self.hosts = hosts;
                self.cursor = self.cursor.min(self.hosts.len().saturating_sub(1));
            }
            Err(reason) => self.problem = reason,
        }
        self.refresh = Instant::now() + Duration::from_secs(1);
        view.waker().wake_after(Duration::from_secs(1));
        view.request_frame();
    }

    fn execute(&mut self, view: View, op: &'static str, name: String, route: String) {
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        self.problem.clear();
        let waker = view.waker();
        std::thread::spawn(move || {
            let _ = tx.send(bridge::change(op, &name, &route));
            waker.wake();
        });
    }

    fn act(&mut self, view: View, action: Action) -> bool {
        if action == Action::Close {
            return false;
        }
        if self.pending.is_some() {
            return true;
        }
        self.problem.clear();
        match action {
            Action::Add => {
                self.edit = Some(Editor {
                    name: String::new(),
                    route: String::new(),
                    existing: false,
                    address: false,
                    selected: false,
                })
            }
            Action::Cancel => self.edit = None,
            Action::Name | Action::Address => {
                if let Some(e) = &mut self.edit {
                    e.address = action == Action::Address || e.existing;
                    e.selected = true;
                }
            }
            Action::Save => {
                if let Some(e) = &self.edit {
                    self.execute(
                        view,
                        if e.existing { "set" } else { "add" },
                        e.name.trim().into(),
                        e.route.trim().into(),
                    );
                }
            }
            Action::Edit(i) | Action::Select(i) | Action::Open(i) | Action::Toggle(i) => {
                let Some(h) = self.hosts.get(i) else { return true };
                self.cursor = i;
                if h.state == "incoming" && !matches!(action, Action::Toggle(_)) {
                    return true;
                }
                match action {
                    Action::Edit(_) => {
                        self.edit = Some(Editor {
                            name: h.name.clone(),
                            route: h.route.clone(),
                            existing: true,
                            address: true,
                            selected: true,
                        })
                    }
                    Action::Select(_) => {}
                    _ => {
                        let op = if matches!(action, Action::Open(_)) {
                            "open"
                        } else if h.state == "offline" {
                            "connect"
                        } else {
                            "disconnect"
                        };
                        self.execute(view, op, h.name.clone(), String::new());
                    }
                }
            }
            Action::Close => unreachable!(),
        }
        true
    }

    fn insert(&mut self, text: &str, backspace: bool) {
        if let Some(e) = &mut self.edit {
            let field = if e.address { &mut e.route } else { &mut e.name };
            if e.selected {
                field.clear();
            } else if backspace {
                field.pop();
            }
            e.selected = false;
            if !backspace {
                field.extend(
                    text.chars()
                        .take_while(|c| !c.is_control())
                        .take(2048usize.saturating_sub(field.len())),
                );
            }
            self.problem.clear();
        }
    }

    pub fn input(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64) -> bool {
        let mut choose = None;
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) => match key.code {
                0x35 => {
                    choose = Some(if self.edit.is_some() {
                        Action::Cancel
                    } else {
                        Action::Close
                    })
                }
                0x30 if let Some(e) = &mut self.edit => {
                    e.address = e.existing || !e.address;
                    e.selected = true;
                }
                0x24 | 0x4c => {
                    choose = Some(match &self.edit {
                        Some(e) if !e.address => Action::Address,
                        Some(_) => Action::Save,
                        None if self.hosts.is_empty() => Action::Add,
                        None => Action::Open(self.cursor),
                    })
                }
                0x33 => self.insert("", true),
                0x7e if self.edit.is_none() => self.cursor = self.cursor.saturating_sub(1),
                0x7d if self.edit.is_none() => self.cursor = (self.cursor + 1).min(self.hosts.len().saturating_sub(1)),
                _ if self.edit.is_some() => self.insert(&key.text, false),
                _ if key.characters == "+" => choose = Some(Action::Add),
                _ if key.characters == " " => choose = Some(Action::Toggle(self.cursor)),
                _ => {}
            },
            Event::Text(text) | Event::Paste(text) => self.insert(text, false),
            Event::Command(_) => {
                if let Some(e) = &mut self.edit {
                    e.selected = true
                }
            }
            Event::Scroll(s) if self.edit.is_none() => {
                if s.dy > 0. {
                    self.cursor = self.cursor.saturating_sub(1)
                } else if s.dy < 0. {
                    self.cursor = (self.cursor + 1).min(self.hosts.len().saturating_sub(1))
                }
            }
            Event::Mouse(m) => {
                let scene = self.scene(size, scale);
                let hit = scene
                    .hits
                    .iter()
                    .rev()
                    .find(|(_, rect, _)| rect.contains(m.x, m.y))
                    .map(|(a, _, _)| *a);
                if m.kind == MouseKind::Down {
                    if !scene.frame.contains(m.x, m.y) {
                        return false;
                    }
                    self.pressed = hit;
                }
                if m.kind == MouseKind::Up && self.pressed.take() == hit {
                    choose = match hit {
                        Some(Action::Select(i)) if m.clicks >= 2 => Some(Action::Open(i)),
                        other => other,
                    };
                }
                if m.kind == MouseKind::Moved && self.hover == hit {
                    return true;
                }
                self.hover = hit;
            }
            _ => return true,
        }
        view.request_frame();
        choose.is_none_or(|a| self.act(view, a))
    }

    pub fn scene(&self, size: (usize, usize), scale: f64) -> Scene {
        let px = |n: i32| (n as f64 * scale).round() as i32;
        let w = (size.0 as i32 - px(24)).clamp(px(260), px(624));
        let available = (size.1 as i32 - px(24)).max(px(158));
        let shown = ((available - px(126)) / px(78).max(1)).clamp(1, 6) as usize;
        let n = self.hosts.len().min(shown);
        let h = if self.edit.is_some() {
            px(274)
        } else {
            px(126) + (n as i32 * px(78)).max(px(144))
        };
        let frame = Rect {
            x: (size.0 as i32 - w) / 2,
            y: (size.1 as i32 - h) / 2,
            width: w,
            height: h,
        };
        let mut s = Scene {
            frame,
            scale,
            hits: vec![],
            first: 0,
            rows: vec![],
            local: None,
        };
        let left = frame.x + px(20);
        let right = frame.x + w - px(20);
        let top = frame.y;
        let bottom = top + h;
        let button = |x, y, width| Rect {
            x,
            y,
            width: px(width),
            height: px(26),
        };
        s.hit(Action::Close, button(right - px(24), top + px(12), 26), "close", "map");
        if self.edit.is_some() {
            for (a, y, label) in [(Action::Name, 76, "name"), (Action::Address, 145, "route")] {
                s.hit(
                    a,
                    Rect {
                        x: left,
                        y: top + px(y),
                        width: right - left,
                        height: px(31),
                    },
                    "field",
                    label,
                );
            }
            s.hit(
                Action::Cancel,
                button(right - px(164), bottom - px(43), 70),
                "cancel",
                "map",
            );
            s.hit(Action::Save, button(right - px(86), bottom - px(43), 86), "save", "map");
        } else {
            s.hit(
                Action::Add,
                button(right - px(118), top + px(12), 88),
                "add",
                "computer",
            );
            let wide = w >= px(460);
            let x = if wide { left + px(169) } else { left };
            if wide {
                s.local = Some(Rect {
                    x: left,
                    y: top + h / 2 - px(40),
                    width: px(112),
                    height: px(84),
                });
            }
            s.first = (self.cursor + 1).saturating_sub(n);
            for (k, host) in self.hosts.iter().skip(s.first).take(n).enumerate() {
                let i = s.first + k;
                let y = top + h / 2 + px(2) + (k as i32) * px(78) - (n as i32 * px(78)) / 2 + px(5);
                let row = Rect {
                    x,
                    y,
                    width: right - x,
                    height: px(68),
                };
                s.rows.push(row);
                s.hit(
                    Action::Select(i),
                    row,
                    "computer",
                    &format!("{} {} {} {}", host.name, host.state, host.address, host.detail),
                );
                let connected = host.state != "offline";
                s.hit(
                    Action::Toggle(i),
                    button(right - px(94), y + px(35), 84),
                    if connected { "disconnect" } else { "connect" },
                    &host.name,
                );
                if host.state == "incoming" {
                    continue;
                }
                s.hit(
                    Action::Open(i),
                    button(right - px(94), y + px(7), 84),
                    "open",
                    &host.name,
                );
                if row.width >= px(295) {
                    s.hit(
                        Action::Edit(i),
                        button(right - px(144), y + px(35), 44),
                        "edit",
                        &host.name,
                    );
                }
            }
        }
        s
    }
}

pub struct Scene {
    frame: Rect,
    scale: f64,
    hits: Vec<(Action, Rect, String)>,
    first: usize,
    rows: Vec<Rect>,
    local: Option<Rect>,
}
impl Scene {
    fn hit(&mut self, action: Action, rect: Rect, what: &str, name: &str) {
        let mut parts = name.splitn(2, ' ');
        let id = parts.next().unwrap_or_default();
        self.hits.push((
            action,
            rect,
            format!(
                "{what} {id} {} {} {} {} {}\n",
                rect.x,
                rect.y,
                rect.width,
                rect.height,
                parts.next().unwrap_or_default()
            ),
        ));
    }
    pub fn describe(&self) -> String {
        self.hits.iter().map(|h| h.2.as_str()).collect()
    }

    pub fn marks(&self, model: &Map, theme: &Theme, size: (usize, usize), out: &mut Vec<Mark<'_>>) {
        use super::icons::Icon;
        let scale = self.scale;
        let px = |n: i32| (n as f64 * scale).round() as i32;
        let chrome = &theme.chrome;
        let ink = chrome.label;
        let dim = chrome.secondary;
        let accent = if chrome.card[0] > 145 {
            [22, 101, 206]
        } else {
            [109, 183, 255]
        };
        let green = if chrome.card[0] > 145 {
            [10, 126, 83]
        } else {
            [72, 214, 161]
        };
        let tint = |[r, g, b]: Rgb, a| [r, g, b, a];
        let fill = |x, y, width, height, r, color| card::filled(Rect { x, y, width, height }, r, scale, color);
        let label = |text: &str, style, x, y, width: i32, color, align| Mark::Label {
            text: text.to_owned().into(),
            x,
            y,
            width: width.max(0) as u16,
            color,
            align,
            style,
        };
        let f = self.frame;
        let left = f.x + px(20);
        let right = f.x + f.width - px(20);
        let bottom = f.y + f.height;
        out.push(fill(0, 0, size.0 as i32, size.1 as i32, 0., [0, 0, 0, 75]));
        card::frame(f, scale, theme, out);
        let heading = match &model.edit {
            None => "Computers",
            Some(e) if e.existing => "Edit route",
            _ => "Add computer",
        };
        out.push(Mark::Icon {
            icon: Icon::Computers,
            x: left,
            y: f.y + px(18),
            color: tint(ink, 255),
        });
        out.push(label(
            heading,
            Style::Heading,
            left + px(22),
            f.y + px(30),
            f.width - px(130),
            ink,
            Align::Start,
        ));
        out.push(fill(f.x, f.y + px(50), f.width, 1, 0., chrome.rule));
        if let Some(local) = self.local {
            let mid = local.y + local.height / 2;
            let x = local.x + local.width;
            let center = x + px(28);
            let entry = self.rows.first().map_or(x + px(57), |r| r.x);
            let stroke = px(1).max(1);
            let mut color = dim;
            for (i, r) in self.rows.iter().enumerate() {
                let live = matches!(model.hosts[i + self.first].state.as_str(), "online" | "incoming");
                let c = if live { green } else { dim };
                if live {
                    color = green
                }
                let y = r.y + r.height / 2;
                out.push(fill(
                    center,
                    mid.min(y),
                    (stroke).max(1),
                    (y - mid).abs() + stroke,
                    0.5,
                    tint(c, 158),
                ));
                out.push(fill(center, y, r.x - center, stroke, 0.5, tint(c, 175)));
                out.push(fill(center - px(2), y - px(2), px(5), px(5), 3., tint(c, 255)));
            }
            if self.rows.is_empty() {
                for i in 0..7 {
                    out.push(fill(x + px(8 * i), mid, px(4), stroke, 0.5, tint(dim, 142)));
                }
            } else {
                out.push(fill(x, mid, center - x, stroke, 0.5, tint(color, 190)));
                out.push(fill(
                    center - px(15),
                    mid + px(6),
                    px(30),
                    px(15),
                    4.,
                    tint(chrome.card, 255),
                ));
                out.push(label(
                    "SSH",
                    Style::Caption,
                    x,
                    mid + px(17),
                    entry - x,
                    dim,
                    Align::Center,
                ));
            }
            out.push(card::filled(local, 12., scale, tint(accent, 18)));
            let middle = local.x + local.width / 2;
            // Monitor with a short command prompt.
            out.push(fill(
                middle - px(16),
                local.y + px(14),
                px(32),
                px(21),
                4.,
                tint(accent, 232),
            ));
            out.push(fill(
                middle - px(14),
                local.y + px(16),
                px(28),
                px(17),
                2.,
                tint(chrome.card, 255),
            ));
            out.push(label(
                ">_",
                Style::Code,
                local.x,
                local.y + px(28),
                local.width,
                accent,
                Align::Center,
            ));
            out.push(fill(
                middle - px(2),
                local.y + px(35),
                px(4),
                px(3),
                0.,
                tint(accent, 255),
            ));
            out.push(fill(
                middle - px(9),
                local.y + px(38),
                px(18),
                px(2),
                1.,
                tint(accent, 255),
            ));
            out.push(label(
                "This computer",
                Style::Title,
                local.x,
                local.y + px(58),
                local.width,
                ink,
                Align::Center,
            ));
            out.push(label(
                if cfg!(target_os = "linux") { "Linux" } else { "macOS" },
                Style::Note,
                local.x,
                local.y + px(73),
                local.width,
                dim,
                Align::Center,
            ));
        }
        if model.edit.is_none() && model.hosts.is_empty() {
            let x = self.local.map_or(left, |r| r.x + r.width + px(68));
            let y = f.y + f.height / 2;
            out.push(label(
                "Connect another computer",
                Style::Heading,
                x,
                y - px(15),
                right - x,
                ink,
                Align::Start,
            ));
            out.push(label(
                "Install Moonship there and verify SSH login.",
                Style::Entry,
                x,
                y + px(7),
                right - x,
                dim,
                Align::Start,
            ));
            out.push(label(
                "Use an IP address, DNS name or SSH alias.",
                Style::Entry,
                x,
                y + px(25),
                right - x,
                dim,
                Align::Start,
            ));
        }
        for &(action, r, _) in &self.hits {
            let hot = Some(action) == model.hover;
            let down = Some(action) == model.pressed;
            let (title, primary) = match action {
                Action::Select(i) => {
                    let h = &model.hosts[i];
                    let state = match h.state.as_str() {
                        "online" | "incoming" => green,
                        "offline" => dim,
                        _ => theme.chrome.status[2],
                    };
                    let selected = model.cursor == i;
                    if selected {
                        out.push(card::filled(r, 10., scale, tint(accent, 156)));
                        out.push(fill(
                            r.x + 1,
                            r.y + 1,
                            r.width - 2,
                            r.height - 2,
                            10.,
                            tint(chrome.card, 255),
                        ));
                    }
                    out.push(card::filled(
                        r,
                        10.,
                        scale,
                        if selected {
                            tint(accent, 19)
                        } else if hot {
                            chrome.focus
                        } else {
                            chrome.tile
                        },
                    ));
                    let x = r.x + px(14);
                    let room = r.width - px(122);
                    out.push(fill(x, r.y + px(15), px(8), px(8), 4., tint(state, 255)));
                    out.push(label(
                        &if h.state == "incoming" {
                            format!("SSH client {}", h.name)
                        } else {
                            h.name.clone()
                        },
                        Style::Title,
                        x + px(15),
                        r.y + px(23),
                        room - px(14),
                        ink,
                        Align::Start,
                    ));
                    out.push(label(&h.address, Style::Code, x, r.y + px(41), room, dim, Align::Start));
                    let status = match h.state.as_str() {
                        "offline" if !h.detail.is_empty() => format!("Offline   ·   {}", h.detail),
                        "online" if !h.detail.is_empty() => format!("Online   ·   {}", h.detail),
                        "incoming" => "Incoming".into(),
                        "online" => "Online".into(),
                        "retrying" => "Reconnecting".into(),
                        "connecting" => "Connecting".into(),
                        _ => "Offline".into(),
                    };
                    out.push(label(
                        &status,
                        Style::Caption,
                        x,
                        r.y + px(57),
                        room - px(36),
                        state,
                        Align::Start,
                    ));
                    continue;
                }
                Action::Name | Action::Address => {
                    let e = model.edit.as_ref().unwrap();
                    let address = action == Action::Address;
                    let active = e.address == address;
                    let text = if address { &e.route } else { &e.name };
                    out.push(label(
                        if address { "SSH address or alias" } else { "Name" },
                        Style::Title,
                        r.x,
                        r.y - px(7),
                        r.width,
                        ink,
                        Align::Start,
                    ));
                    out.push(card::filled(
                        r,
                        7.,
                        scale,
                        if active { tint(accent, 240) } else { chrome.rule },
                    ));
                    out.push(fill(
                        r.x + px(1),
                        r.y + px(1),
                        r.width - px(2),
                        r.height - px(2),
                        6.,
                        tint(chrome.window, 255),
                    ));
                    if e.selected && active && !text.is_empty() {
                        out.push(fill(
                            r.x + px(6),
                            r.y + px(5),
                            r.width - px(12),
                            r.height - px(10),
                            3.,
                            tint(accent, 67),
                        ))
                    }
                    let hint = if address { "name@computer.local" } else { "studio" };
                    let typed = if active && !e.selected && !text.is_empty() {
                        format!("{text}│")
                    } else {
                        text.clone()
                    };
                    out.push(label(
                        if text.is_empty() { hint } else { &typed },
                        Style::Entry,
                        r.x + px(10),
                        r.y + px(20),
                        r.width - px(20),
                        if text.is_empty() { dim } else { ink },
                        Align::Start,
                    ));
                    continue;
                }
                Action::Close => {
                    if hot {
                        out.push(card::filled(r, 12., scale, chrome.tile));
                    }
                    out.push(Mark::Icon {
                        icon: Icon::Close,
                        x: r.x + px(6),
                        y: r.y + px(6),
                        color: tint(dim, 255),
                    });
                    continue;
                }
                Action::Save => ("Save", true),
                Action::Cancel => ("Cancel", false),
                Action::Add => ("+  Add", true),
                Action::Open(_) => ("Open", true),
                Action::Edit(_) => ("Edit", false),
                Action::Toggle(i) => {
                    if model.hosts[i].state == "offline" {
                        ("Connect", false)
                    } else {
                        ("Disconnect", false)
                    }
                }
            };
            if primary || hot {
                out.push(card::filled(
                    r,
                    7.,
                    scale,
                    tint(
                        if primary { accent } else { dim },
                        if down {
                            84
                        } else if hot {
                            54
                        } else {
                            31
                        },
                    ),
                ));
            }
            out.push(label(
                title,
                Style::Entry,
                r.x,
                r.y + px(17),
                r.width,
                if primary { accent } else { dim },
                Align::Center,
            ));
        }
        let editing = model.edit.is_some();
        let base = bottom - px(if editing { 75 } else { 19 });
        let (note, c) = if !model.problem.is_empty() {
            (model.problem.as_str(), chrome.status[4])
        } else if model.pending.is_some() {
            ("Updating connection…", accent)
        } else if editing {
            ("Verify the SSH host first. For a custom port append  --port 2222.", dim)
        } else if model.hosts.is_empty() {
            ("Programs keep running on their computer after you disconnect.", dim)
        } else {
            (
                if model.hosts.get(model.cursor).is_some_and(|h| h.state == "incoming") {
                    "↑↓  Select       Space  Disconnect this SSH client"
                } else {
                    "↑↓  Select       ↩  Open window       Space  Connect or disconnect"
                },
                dim,
            )
        };
        if !editing {
            out.push(fill(f.x, bottom - px(44), f.width, 1, 0., chrome.rule));
        }
        out.push(label(
            note,
            Style::Note,
            left,
            base,
            right - left - px(if editing || model.hosts.is_empty() { 0 } else { 50 }),
            c,
            Align::Start,
        ));
        if !editing && !model.hosts.is_empty() {
            out.push(label(
                &format!("{} / {}", model.cursor + 1, model.hosts.len()),
                Style::Note,
                right - px(50),
                base,
                px(50),
                dim,
                Align::End,
            ));
        }
    }
}

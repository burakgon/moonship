//! Servers and forwarded ports use the same typed inventory and preview
//! actions as the palette. Browsing the list never starts a forward.
use super::*;
use crate::app::{
    card::{Paint, tint},
    icons::Icon,
    sidebar::Tool,
    switcher::PortAction,
    text_field::TextField,
};

#[derive(Default)]
pub(super) struct Services {
    picker: Option<Switcher>,
    filter: TextField,
    focused: bool,
    offset: f64,
    pressed: Option<Hit>,
    hover: Option<Hit>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hit {
    Tool(Tool),
    Filter,
    Reload,
    Protocol,
    Clear,
    Back,
    Item(u32),
}
struct Scene {
    marks: Vec<Mark<'static>>,
    cursor: Option<Rect>,
    hits: Vec<(Hit, Rect)>,
    count: usize,
    limit: f64,
    info: String,
}
fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect {
        x,
        y,
        width: w.max(0),
        height: h.max(0),
    }
}

impl Services {
    pub fn tool(&self) -> Option<Tool> {
        self.picker
            .as_ref()
            .map(|s| if s.has_ports() { Tool::Ports } else { Tool::Servers })
    }
    /// Whether its filter has the keyboard.
    pub fn typing(&self) -> bool {
        self.focused && self.picker.as_ref().is_some_and(|p| p.details.is_none())
    }
    fn set(&mut self, picker: Switcher) {
        *self = Self {
            picker: Some(picker),
            ..Self::default()
        };
    }
    fn scene(&self, panel: Rect, scale: f64, theme: &Theme) -> Scene {
        use std::fmt::Write;
        let picker = self.picker.as_ref().unwrap();
        let px = |v: f64| (v * scale).round() as i32;
        let mut marks = vec![];
        let mut hits = vec![];
        let mut p = Paint {
            marks: &mut marks,
            scale,
        };
        let mut cursor = None;
        let mut info = format!(
            "services {}\n",
            if picker.has_ports() {
                "ports"
            } else if picker.https() {
                "https"
            } else {
                "http"
            }
        );
        let c = &theme.chrome;
        let x = panel.x + px(9.);
        let w = panel.width - 2 * px(9.);
        let mut y = panel.y + px(49.);
        let h = px(29.);
        let line = px(45.).max(1);
        let title = rect(x, y, w, h);
        let message = if let Some(menu) = &picker.details {
            let scheme = if menu.secure { "HTTPS" } else { "HTTP" };
            let text = format!("‹   {scheme} :{}   ·   {}", menu.server.port, menu.route.name());
            p.text(title, &text, Style::Title, Align::Start, c.label);
            hits.push((Hit::Back, title));
            y += h + px(7.);
            menu.feedback.unwrap_or_default()
        } else {
            let reload = rect(x + w - h, y, h, h);
            let mut label = Rect { width: w - h, ..title };
            if picker.has_servers() {
                let button = rect(reload.x - px(67.), y, px(64.), h);
                p.fill(button, 6., c.tile);
                p.text(
                    button,
                    if picker.https() { "HTTPS  ⌄" } else { "HTTP  ⌄" },
                    Style::Message,
                    Align::Center,
                    c.label,
                );
                hits.push((Hit::Protocol, button));
                label.width -= px(69.);
            }
            p.text(
                label,
                if picker.has_ports() {
                    "Forwarded ports"
                } else {
                    "Servers"
                },
                Style::Title,
                Align::Start,
                c.label,
            );
            p.icon(reload, Icon::Refresh, c.secondary);
            hits.push((Hit::Reload, reload));
            y += h + px(6.);
            let input = rect(x, y, w, h);
            p.fill(input, 6., if self.focused { tint(c.status[1], 26) } else { c.group });
            p.icon(Rect { width: h, ..input }, Icon::Search, c.secondary);
            let field = rect(x + h, y, w - 2 * h, h);
            cursor = self
                .filter
                .paint(&mut p, theme, field, self.focused, "Filter by app or port");
            hits.push((Hit::Filter, field));
            if !self.filter.value.is_empty() {
                let clear = rect(x + w - h, y, h, h);
                p.icon(clear, Icon::Close, c.secondary);
                hits.push((Hit::Clear, clear));
            }
            y += h + px(10.);
            picker.empty_services()
        };
        let end = panel.y + panel.height - px(5.);
        let targets = picker.targets();
        let detail = picker.details.is_some();
        let message = if targets.is_empty() || detail { message } else { "" };
        if !message.is_empty() {
            let r = rect(x, y, w, h);
            p.text(r, message, Style::Entry, Align::Center, c.secondary);
            y += h + px(4.);
            if targets.is_empty() && picker.has_ports() && picker.text.value.is_empty() {
                p.text(
                    rect(x, y, w, h),
                    "Forward a remote server to see it here.",
                    Style::Note,
                    Align::Center,
                    c.secondary,
                );
            }
        }
        let line = if detail {
            ((end - y) / targets.len().max(1) as i32).clamp(px(22.), line)
        } else {
            line
        };
        let count = (((end - y) / line).max(1)) as usize;
        let limit = targets.len().saturating_sub(count) as f64;
        let start = self.offset.clamp(0., limit) as usize;
        let chosen = if self.focused { picker.chosen(&targets) } else { None };
        for &id in targets.iter().skip(start).take(count) {
            let r = rect(x, y, w, line - px(2.));
            let selected = self.hover == Some(Hit::Item(id)) || chosen == Some(id);
            let (name, detail, danger) = if let Some(menu) = &picker.details {
                let Some(a) = menu.action(id) else {
                    continue;
                };
                let (name, note) = menu.labels(a);
                (name.into(), note, a == PortAction::Stop)
            } else if let Some(port) = picker.port(id) {
                (
                    format!(":{}  ·  {}", port.server.port, port.route.name()),
                    port.address(),
                    false,
                )
            } else if let Some((route, server)) = picker.source(id) {
                (
                    format!(":{}  ·  {}", server.port, server.runtime),
                    if route.remote() {
                        route.name().to_owned()
                    } else {
                        server.url(picker.https())
                    },
                    false,
                )
            } else {
                continue;
            };
            if selected {
                p.fill(r, 7., tint(c.status[1], 28));
            }
            let inner = p.inset(r, 6., 0.);
            let ink = if danger { c.status[4] } else { c.label };
            if line < px(38.) {
                p.text(inner, &name, Style::Entry, Align::Start, ink);
            } else {
                let top = Rect {
                    height: line / 2,
                    ..inner
                };
                p.text(top, &name, Style::Title, Align::Start, ink);
                p.text(
                    Rect {
                        y: top.y + top.height - px(2.),
                        ..top
                    },
                    &detail,
                    Style::Note,
                    Align::Start,
                    c.secondary,
                );
            }
            hits.push((Hit::Item(id), r));
            y += line;
        }
        if limit > 0. {
            let full = line * count as i32;
            let len = ((full as f64) * count as f64 / targets.len() as f64).max(px(15.) as f64) as i32;
            let top = y - full + ((full - len) as f64 * start as f64 / limit) as i32;
            p.fill(
                rect(panel.x + panel.width - px(5.), top, px(3.), len),
                2.,
                tint(c.label, 62),
            );
        }
        for (action, r) in &hits {
            let name = match action {
                Hit::Filter => "filter",
                Hit::Protocol => "protocol",
                Hit::Reload => "reload",
                Hit::Clear => "clear",
                Hit::Back => "back",
                Hit::Item(i) => {
                    let _ = writeln!(info, "services row-{i} {r}");
                    continue;
                }
                Hit::Tool(_) => continue,
            };
            let _ = writeln!(info, "services {name} {r}");
        }
        Scene {
            marks,
            hits,
            cursor,
            count,
            limit,
            info,
        }
    }
    pub fn describe(&self, panel: Rect, scale: f64, t: &Theme, out: &mut String) {
        out.push_str(&self.scene(panel, scale, t).info);
    }
    pub fn draw(&self, view: View, panel: Rect, scale: f64, t: &Theme, out: &mut Vec<Mark<'_>>) {
        let scene = self.scene(panel, scale, t);
        if let Some(c) = scene.cursor {
            view.set_text_cursor(
                c.x.max(0) as usize,
                c.y.max(0) as usize,
                c.width as usize,
                c.height as usize,
            );
        }
        out.extend(scene.marks);
    }
    pub fn refresh_ports(&mut self, ports: Vec<crate::app::forwards::Port>) {
        if let Some(picker) = self.picker.as_mut().filter(|p| p.has_ports()) {
            self.pressed = None;
            picker.refresh_ports(ports);
        }
    }
}

impl Viewer {
    fn open_services(&mut self, view: View, tool: Tool) {
        let picker = match tool {
            Tool::Servers => {
                let waker = view.waker();
                let unavailable = self.connection.stale().then_some("Computer offline");
                Switcher::servers(self.connection.clone(), unavailable, move || waker.wake())
            }
            Tool::Ports => {
                self.forwards.retain_live();
                Switcher::ports(self.forwards.list())
            }
            _ => {
                self.services = Services::default();
                return;
            }
        };
        self.services.set(picker);
    }
    fn service_action(&mut self, view: View, hit: Hit) {
        use Hit::*;
        let dock = &mut self.services;
        match hit {
            Tool(tool) => self.open_services(view, tool),
            Filter => dock.focused = true,
            Reload => {
                let Some(kind) = dock.tool() else {
                    return;
                };
                let https = dock.picker.as_ref().is_some_and(Switcher::https);
                let query = std::mem::take(&mut dock.filter);
                self.open_services(view, kind);
                if let Some(p) = self.services.picker.as_mut() {
                    p.set_https(https);
                    p.set_text(query.value.clone());
                    self.services.filter = query;
                }
            }
            Protocol => {
                if let Some(p) = &mut dock.picker {
                    p.set_https(!p.https());
                }
            }
            Clear => {
                dock.filter = TextField::default();
                if let Some(p) = &mut dock.picker {
                    p.set_text(String::new());
                }
                dock.focused = true;
                dock.offset = 0.;
            }
            Back => {
                if let Some(p) = &mut dock.picker {
                    p.back();
                    dock.focused = false;
                }
            }
            Item(id) => {
                let Some(mut picker) = dock.picker.take() else {
                    return;
                };
                if !picker.has_ports() && !picker.on_route(&self.connection) {
                    return;
                }
                let keep = self.preview_step(view, &mut picker, Some(id));
                if !keep {
                    picker.back();
                }
                if picker.has_ports() {
                    picker.refresh_ports(self.forwards.list());
                }
                if picker.has_ports() || picker.on_route(&self.connection) {
                    self.services.picker = Some(picker);
                    self.services.focused = keep;
                    self.services.offset = 0.;
                    self.services.hover = None;
                }
            }
        }
    }
    pub(super) fn services_input(&mut self, view: View, event: &Event) -> bool {
        use Hit::*;
        let dock = &mut self.services;
        if let Some(picker) = &mut dock.picker {
            if picker.has_servers() && !picker.on_route(&self.connection) {
                *dock = Services::default();
            } else if matches!(event, Event::Wake) && picker.refresh_servers() {
                dock.pressed = None;
                view.request_frame();
            }
        }
        if matches!(event, Event::Left | Event::Focus(false) | Event::Resized { .. }) {
            dock.pressed = None;
            dock.hover = None;
            if !matches!(event, Event::Left) {
                dock.focused = false;
            }
            return false;
        }
        let Some(bar) = &self.bar else {
            return false;
        };
        let Some(panel) = bar.inspector() else {
            dock.focused = false;
            return false;
        };
        if self.pages.visible()
            || self.inbox.as_ref().is_some_and(|i| i.visible)
            || self.switching.is_some()
            || self.renaming.is_some()
            || self.screen.is_some()
            || self.computers.is_some()
            || self.changes.is_some()
            || self.workspaces.as_ref().is_some_and(|w| w.visible)
            || self.closing.is_some()
            || self.hooking.is_some()
            || self.files.as_ref().is_some_and(|f| !f.alongside_tree())
            || self.pressed.is_some()
            || self.pressed_tool.is_some()
            || bar.dragging()
        {
            dock.focused = false;
            dock.pressed = None;
            return false;
        }
        let scale = self.glyphs.scale;
        let mut act = None;
        let mut filter_changed = false;
        match event {
            Event::Mouse(m) => {
                let tool = match bar.button_at(m.x, m.y) {
                    Some(Button::Tool(t @ (sidebar::Tool::Servers | sidebar::Tool::Ports))) => Some(t),
                    Some(Button::Tool(sidebar::Tool::Files)) if dock.picker.is_some() => Some(sidebar::Tool::Files),
                    _ => None,
                };
                let inside = dock.picker.is_some()
                    && m.y >= (panel.y as f64 + 44. * scale)
                    && panel.contains(m.x, m.y)
                    && !bar.inspector_grip(m.x, m.y);
                if !inside && tool.is_none() && dock.pressed.is_none() {
                    if dock.hover.take().is_some() {
                        view.request_frame();
                    }
                    if m.kind == MouseKind::Down && dock.focused {
                        dock.focused = false;
                        view.request_frame();
                    }
                    return false;
                }
                let target = if inside {
                    dock.scene(panel, scale, &self.theme)
                        .hits
                        .into_iter()
                        .find(|(_, r)| r.contains(m.x, m.y))
                } else {
                    tool.map(|t| (Tool(t), panel))
                };
                let hit = target.map(|(h, _)| h);
                match m.kind {
                    MouseKind::Down if m.button == 0 => {
                        if let Some((Filter, r)) = target {
                            dock.filter
                                .locate(m.x, r, scale, m.modifiers & modifiers::SHIFT != 0, m.clicks);
                            dock.focused = true;
                        }
                        dock.pressed = hit;
                    }
                    MouseKind::Up if m.button == 0 => {
                        if dock.pressed.take() == hit {
                            act = hit;
                        }
                    }
                    MouseKind::Moved => {
                        native::set_pointer(match hit {
                            Some(Filter) => Pointer::Text,
                            Some(_) => Pointer::Link,
                            None => Pointer::Arrow,
                        });
                        if dock.hover == hit {
                            return true;
                        }
                        dock.hover = hit;
                        if let Some(b) = &mut self.bar {
                            b.point_at(Some((m.x, m.y)));
                        }
                        view.tool_tip(tool.map(|t| t.tip()));
                    }
                    _ => {}
                }
            }
            Event::Scroll(s) if dock.picker.is_some() && panel.contains(s.x, s.y) => {
                let scene = dock.scene(panel, scale, &self.theme);
                dock.offset = (dock.offset - s.dy / if s.precise { 45. } else { 1. }).clamp(0., scene.limit);
                dock.pressed = None;
                dock.hover = None;
            }
            _ if !dock.focused => return false,
            Event::Key(k) if k.kind == Some(KeyKind::Down) => {
                let count = dock.scene(panel, scale, &self.theme).count;
                let Some(p) = dock.picker.as_mut() else {
                    return false;
                };
                let ids = p.targets();
                match k.code {
                    ESCAPE if !k.composing => {
                        if p.details.is_some() {
                            act = Some(Back);
                        } else {
                            dock.focused = false;
                        }
                    }
                    RETURN | ENTER if !k.composing && !k.repeat => act = p.chosen(&ids).map(Item),
                    UP | DOWN if !k.composing => {
                        p.step(if k.code == UP { -1 } else { 1 }, ids.len());
                        let n = p.chosen_index(ids.len());
                        dock.offset = dock.offset.clamp(n.saturating_sub(count - 1) as f64, n as f64);
                    }
                    _ if p.details.is_none() => filter_changed = dock.filter.edit_key(view, k),
                    _ => {}
                }
            }
            Event::Key(_) => return true,
            Event::Text(t) | Event::Paste(t) if dock.picker.as_ref().is_some_and(|p| p.details.is_none()) => {
                filter_changed = dock.filter.insert(t, matches!(event, Event::Paste(_)));
            }
            Event::Marked { text, selected } => {
                dock.filter.composing = text.clone();
                dock.filter.composing_cursor = *selected;
            }
            Event::Copy => {
                if let Some(s) = dock.filter.selected_text() {
                    let _ = view.set_pasteboard_text(s);
                }
            }
            Event::Command(n) if Command::numbered(*n) == Some(Command::SelectAll) => dock.filter.select_all(),
            Event::Command(_) => {
                dock.focused = false;
                return false;
            }
            Event::Text(_) | Event::Paste(_) | Event::Drop { .. } => return true,
            _ => return false,
        }
        if filter_changed && let Some(p) = dock.picker.as_mut() {
            p.set_text(dock.filter.value.clone());
            dock.offset = 0.;
            dock.hover = None;
        }
        if let Some(a) = act {
            self.service_action(view, a);
        }
        view.request_frame();
        true
    }
}

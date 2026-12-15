//! Start a conversation. The draft outlives the model picker, discovery
//! and recoverable send failures. A picker never submits the draft.
mod submit;
pub(crate) use submit::Submission;
use super::{
    card,
    connection::Connection,
    glyphs::{Glyphs, Style},
    icons::Icon,
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::{Rgb, Theme},
};
use crate::{
    directory::Provider,
    models::{Catalog, Model, effort_label},
    wire::{Reply, Request},
};
use std::sync::mpsc::{self, Receiver};

#[derive(Debug)]
pub struct FirstMessage {
    pub provider: Provider,
    pub task: bool,
    pub separate: bool,
    submitted: Option<(bool, crate::consult::Question)>,
    pub error: String,
    pub waiting: Option<Receiver<(Request, Reply)>>,
    folder: String,
    host: Option<String>,
    loading: Option<Receiver<Catalog>>,
    login: Option<String>,
    models: Vec<Model>,
    chosen: usize,
    effort: String,
    picker: Option<Picker>,
    hover: Option<Action>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Close,
    Ask,
    Task,
    Separate,
    Model,
    Effort,
    Option(usize),
    Send,
    Retry,
    Back,
}

#[derive(Debug)]
struct Picker {
    levels: bool,
    filter: String,
    at: usize,
}

impl FirstMessage {
    pub fn new(provider: Provider, folder: &str) -> Self {
        let folder = std::env::var("HOME")
            .ok()
            .and_then(|home| std::path::Path::new(folder).strip_prefix(home).ok().map(|p| p.display().to_string()))
            .map_or_else(|| folder.to_owned(), |p| if p.is_empty() { "~".into() } else { format!("~/{p}") });
        Self {
            provider,
            folder,
            host: None,
            task: false,
            separate: false,
            submitted: None,
            error: String::new(),
            waiting: None,
            loading: None,
            login: None,
            models: vec![],
            chosen: 0,
            effort: String::new(),
            picker: None,
            hover: None,
        }
    }

    pub fn load(&mut self, connection: Connection, wake: impl FnOnce() + Send + 'static) {
        self.host = connection.host().map(|dest| dest.name.clone());
        if self.provider.custom() || self.loading.is_some() {
            return;
        }
        let agent = self.provider.agent.clone();
        self.login = None;
        let (tx, rx) = mpsc::channel();
        self.loading = Some(rx);
        std::thread::spawn(move || {
            if tx.send(connection.models(&agent)).is_ok() {
                wake();
            }
        });
    }

    /// A lost acknowledgement can be retried from this same sheet. Keep
    /// the receipt key for identical work, even over a bridge interruption.
    pub fn prepare(&mut self, mut q: crate::consult::Question) -> Result<crate::consult::Question, String> {
        if let Some((tab, old)) = &self.submitted && self.separate == *tab {
            q.key.clone_from(&old.key);
            if &q == old { return Ok(q); }
        }
        q.key = crate::consult::receipt()?;
        q.check()?;
        self.submitted = Some((self.separate, q.clone()));
        Ok(q)
    }

    pub fn ready(&self) -> bool {
        self.loading.is_none() && self.login.is_none() && self.waiting.is_none() && self.picker.is_none()
    }

    pub fn refresh(&mut self, connection: &Connection) -> bool {
        let Some(rx) = &self.loading else { return false };
        let catalog = match rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return false,
            result => result.unwrap_or_default(),
        };
        self.loading = None;
        self.login = catalog.sign_in.then(|| {
            let host = if connection.remote() { connection.name() } else { "this computer" };
            format!("Run agy login on {host}, then retry")
        });
        self.models = catalog.models;
        // Codex can list a cloud catalog even when it is configured for a
        // different provider. This local choice omits both CLI overrides.
        // Never read the host's config or add this row to the wire catalog.
        if self.provider.agent == "codex" && !self.models.is_empty() {
            self.models.insert(0, Model {
                id: String::new(), label: "CLI default".into(), efforts: vec![], default: String::new(),
            });
        }
        self.select_model(0);
        // A remembered choice is only valid if this host still offers it.
        if let Some(previous) = connection.last_model(&self.provider.agent) {
            let (_, level) = crate::models::split(&previous);
            if let Some(index) = self.models.iter().position(|m| m.selection(&self.provider.agent, level) == previous) {
                self.chosen = index;
                self.effort = level.into();
            }
        }
        true
    }

    fn select_model(&mut self, at: usize) {
        self.chosen = at;
        self.effort = self.models.get(at).map(|m| m.default.clone()).unwrap_or_default();
    }

    pub fn selection(&self) -> String {
        self.models.get(self.chosen).map(|m| m.selection(&self.provider.agent, &self.effort)).unwrap_or_default()
    }

    fn levels(&self) -> bool {
        self.picker.as_ref().is_some_and(|p| p.levels)
    }
    fn choices(&self) -> Vec<(&str, String)> {
        if self.levels() {
            let m = &self.models[self.chosen];
            let mut levels: Vec<_> = m.efforts.iter().map(|e| (e.as_str(), effort_label(e))).collect();
            if m.default.is_empty() {
                levels.insert(0, ("", "Provider default".to_owned()));
            }
            levels
        } else {
            self.models.iter().map(|m| (m.id.as_str(), m.label.clone())).collect()
        }
    }
    fn matches(&self) -> Vec<usize> {
        let Some(p) = &self.picker else { return vec![] };
        let term = p.filter.trim().to_lowercase();
        self.choices()
            .iter()
            .enumerate()
            .filter_map(|(i, (id, label))| {
                (term.is_empty() || label.to_lowercase().contains(&term) || id.to_lowercase().contains(&term)).then_some(i)
            })
            .collect()
    }
    fn selected(&self) -> usize {
        if self.levels() { self.choices().iter().position(|(id, _)| *id == self.effort).unwrap_or(0) } else { self.chosen }
    }
    pub fn filter(&mut self, text: &str) -> bool {
        let Some(picker) = &mut self.picker else { return false };
        self.hover = None;
        let room = 128usize.saturating_sub(picker.filter.chars().count());
        picker.filter.extend(text.chars().filter(|c| !c.is_control()).take(room));
        picker.at = 0;
        true
    }
    pub fn step(&mut self, by: isize) -> bool {
        let last = self.matches().len().saturating_sub(1);
        let Some(p) = &mut self.picker else { return false };
        self.hover = None;
        p.at = p.at.saturating_add_signed(by).min(last);
        true
    }
    pub fn picking(&self) -> bool { self.picker.is_some() }

    pub fn key(&mut self, code: u16, typed: &str) -> bool {
        if self.picker.is_none() {
            match code {
                0x7d if !self.models.is_empty() => self.act(Action::Model),
                0x7e if self.models.get(self.chosen).is_some_and(|m| !m.efforts.is_empty()) => self.act(Action::Effort),
                _ => return false,
            }
            return true;
        }
        match code {
            0x35 => self.act(Action::Back),
            0x7d | 0x30 => {
                self.step(1);
            }
            0x7e => {
                self.step(-1);
            }
            0x24 | 0x4c => {
                if let Some(&i) = self.matches().get(self.picker.as_ref().unwrap().at) {
                    self.act(Action::Option(i));
                }
            }
            0x33 => {
                self.hover = None;
                if let Some(p) = &mut self.picker {
                    p.filter.pop();
                    p.at = 0;
                }
            }
            _ => {
                self.filter(typed);
            }
        }
        true
    }
    pub fn point(&mut self, action: Option<Action>) -> bool {
        if self.hover == action {
            return false;
        }
        // Moving across a row must never scroll the list out from under
        // the pointer. Return always acts on the keyboard highlight.
        self.hover = action;
        true
    }
    pub fn act(&mut self, action: Action) {
        self.hover = None;
        self.error.clear();
        match action {
            Action::Ask => self.task = false,
            Action::Task => self.task = true,
            Action::Separate => self.separate = !self.separate,
            Action::Model | Action::Effort => {
                self.picker = Some(Picker { levels: action == Action::Effort, filter: String::new(), at: 0 });
                let at = self.selected();
                self.picker.as_mut().unwrap().at = at;
            }
            Action::Option(i) => {
                if self.levels() {
                    self.effort = self.choices()[i].0.to_owned();
                } else {
                    self.select_model(i);
                }
                self.picker = None;
            }
            Action::Back => self.picker = None,
            _ => {}
        }
    }
}

pub struct Card {
    scale: f64,
    pub(super) panel: Rect,
    pub(super) field: Rect,
    controls: Vec<(Action, Rect)>,
    options: Vec<(usize, String, String)>,
    count: usize,
}

impl Card {
    pub fn new(size: (usize, usize), scale: f64, m: &FirstMessage) -> Self {
        let px = |n: f64| (n * scale).round() as i32;
        let (w, h) = (size.0 as i32, size.1 as i32);
        let width = px(598.).min((w - px(28.)).max(0));
        let pad = px(if width < px(400.) { 12. } else { 18. });
        let room = (width - 2 * pad).max(0);
        let narrow = width < px(446.);
        let compact = narrow && h < px(264.);
        let (top, bottom, mode, footer, offset) = if compact {
            (77., 105., 41., 41., 37.)
        } else if narrow {
            (84., 110., 44., 48., 41.)
        } else {
            (56., 82., 12., 48., 0.)
        };
        let (top, bottom) = (px(top), px(bottom));
        let available = (h - px(24.)).max(0);
        let matches = m.matches();
        let visible = ((available - px(92.)) / px(35.)).clamp(1, 8) as usize;
        let n = visible.min(matches.len().max(1));
        let writing = (available * 36 / 100).clamp(px(105.), px(320.));
        let height = if m.picker.is_some() { px(92.) + n as i32 * px(35.) } else { top + bottom + writing }.min(available);
        let panel = Rect { x: (w - width) / 2, y: ((h - height) / 3).max(0), width, height };
        let (x, y) = (panel.x + pad, panel.y);
        let field = Rect { x, y: y + top, width: room, height: (height - top - bottom).max(0) };
        let mut controls = vec![];
        let mut options = vec![];
        let mut add = |a, x, y, width, height| controls.push((a, Rect { x, y, width, height }));
        if let Some(p) = &m.picker {
            add(Action::Back, x + room - px(32.), y + px(10.), px(32.), px(32.));
            let choices = m.choices();
            let start = p.at.saturating_sub(n - 1);
            for (row, &i) in matches.iter().skip(start).take(n).enumerate() {
                let (id, label) = &choices[i];
                options.push((i, id.to_string(), label.clone()));
                add(Action::Option(i), x, y + px(52.) + row as i32 * px(35.), room, px(34.));
            }
        } else {
            add(Action::Close, x + room - px(26.), y + px(12.), px(28.), px(28.));
            let mode_x = if narrow { x } else { x + room - px(164.) };
            let mode_y = y + px(mode);
            add(Action::Ask, mode_x, mode_y, px(55.), px(28.));
            add(Action::Task, mode_x + px(55.), mode_y, px(69.), px(28.));
            let send = px(if narrow { 94. } else { 112. }).min(room);
            let foot = y + height - px(footer);
            add(Action::Send, x + room - send, foot, send, px(32.));
            let toggle = px(89.).min(room);
            add(Action::Separate, x + room - toggle, field.y + field.height + px(1.), toggle, px(24.));
            if !m.provider.custom() && m.loading.is_none() {
                let effort = m.models.get(m.chosen).is_some_and(|m| !m.efforts.is_empty());
                let fallback = m.models.is_empty() && !narrow && m.login.is_none();
                let space = if narrow { room } else { room - send - px(if fallback { 80. } else { 24. }) };
                let a = if effort { px(128.).min(space / 2) } else { 0 };
                let b = (space - a - px(8.)).clamp(0, px(240.));
                let at = foot - px(offset);
                add(if m.models.is_empty() { Action::Retry } else { Action::Model }, x, at, b, px(32.));
                if effort {
                    add(Action::Effort, x + b + px(8.), at, a, px(32.));
                }
            }
        }
        Self { scale, panel, field, controls, options, count: matches.len() }
    }

    pub fn hit(&self, x: f64, y: f64) -> Option<Action> {
        self.controls.iter().find_map(|&(a, r)| r.contains(x, y).then_some(a))
    }
    pub fn describe(&self, m: &FirstMessage) -> String {
        let mut text = format!("composer panel {} {} {}\n", self.panel, m.provider.agent, m.selection());
        if !m.picking() {
            text += &format!("composer field {}\n", self.field);
            if m.separate { text += "composer tab on\n"; }
        }
        if let Some(login) = &m.login {
            text += &format!("composer login {} {login}\n", self.panel);
        }
        for &(a, r) in &self.controls {
            if let Action::Option(i) = a {
                if let Some((_, id, label)) = self.options.iter().find(|o| o.0 == i) {
                    let key = if id.is_empty() { "default" } else { id };
                    text += &format!("option {key} {r} {label}\n");
                }
            } else {
                text += &format!("composer {} {r}\n", format!("{a:?}").to_lowercase());
            }
        }
        text
    }
}

impl Card {
    pub fn draw(
        &self,
        m: &FirstMessage,
        draft: &super::multiline::Editor,
        theme: &Theme,
        glyphs: &mut Glyphs,
        marks: &mut Vec<Mark<'_>>,
    ) -> Rect {
        use card::{Paint, tint};
        let (panel, field) = (self.panel, self.field);
        let scale = self.scale;
        let px = |n: f64| (n * scale).round() as i32;
        let c = &theme.chrome;
        let accent: Rgb = if theme.is_dark() { [151, 189, 255] } else { [38, 87, 177] };
        let muted = c.secondary;
        card::frame(panel, scale, theme, marks);
        let mut p = Paint { marks, scale };
        let header = Rect { y: panel.y + px(12.), height: px(28.), ..field };
        let mut caret = Rect { width: px(1.5).max(1), height: px(17.), ..header };
        if let Some(picker) = &m.picker {
            let title = if picker.levels { "Choose effort" } else { "Find a model" };
            let label = if picker.filter.is_empty() { title } else { &picker.filter };
            p.icon(Rect { width: px(18.), ..header }, Icon::Search, muted);
            p.text(Rect { x: header.x + px(26.), width: header.width - px(65.), ..header }, label, Style::Heading, Align::Start, c.label);
            caret.x = header.x + px(26. + glyphs.width(&picker.filter, Style::Heading));
            let foot = Rect { y: panel.y + panel.height - px(38.), ..header };
            let pos = (picker.at + 1).min(self.count);
            p.text(foot, &format!("{pos} / {}", self.count), Style::Note, Align::End, muted);
            p.text(
                Rect { width: foot.width - px(84.), ..foot },
                "↑ ↓  Navigate      ↵  Select      Esc  Back",
                Style::Note,
                Align::Start,
                muted,
            );
            if self.count == 0 {
                p.text(Rect { y: header.y + px(40.), ..header }, "No matches", Style::Entry, Align::Start, muted);
            }
        } else {
            let narrow = panel.width < px(446.);
            p.icon(Rect { width: px(16.), ..header }, Icon::Agent, accent);
            let left = header.x + px(24.);
            let available = header.width - px(if narrow { 60. } else { 205. });
            let title = m.provider.title();
            let title_w = px(glyphs.width(&title, Style::Heading) + 4.).min(available);
            p.text(Rect { x: left, width: title_w, ..header }, &title, Style::Heading, Align::Start, c.label);
            let folder = Rect { x: left + title_w + px(8.), width: available - title_w - px(8.), ..header };
            let mut location = folder;
            if let Some(host) = &m.host {
                let width = px(glyphs.width(host, Style::Note) + 3.).min(folder.width);
                p.text(Rect { width, ..folder }, host, Style::Note, Align::Start, accent);
                location.x += width + px(8.);
                location.width -= width + px(8.);
            }
            let (path, _) = glyphs.tail(&m.folder, Style::Note, location.width.max(0) as usize);
            p.text(location, &path, Style::Note, Align::Start, muted);
            p.fill(field, 10., c.edge);
            p.fill(p.inset(field, 1., 1.), 9., tint(if theme.is_dark() { theme.background } else { c.window }, 255));
            let example = if m.task { "Describe the change to make in this folder…" } else { "Ask about this project…" };
            caret = draft.draw(&mut p, field, theme, example);
            let (hint, color) = if let Some(login) = &m.login {
                (login.as_str(), c.label)
            } else if !m.error.is_empty() {
                (m.error.as_str(), c.status[4])
            } else if m.provider.custom() {
                (if narrow { "Has your account access" } else { "Custom agent · Runs with your account permissions" }, c.status[2])
            } else if m.task {
                ("Can edit files in this folder", if theme.is_dark() { [248, 191, 112] } else { [147, 81, 10] })
            } else if narrow {
                ("Advice only · No edits", muted)
            } else {
                ("Advice only · Can read files here. Terminal output isn’t shared.", muted)
            };
            let info = Rect { y: field.y + field.height + px(1.), height: px(24.), width: (field.width - px(94.)).max(0), ..field };
            p.text(info, hint, Style::Note, Align::Start, color);
            if m.loading.is_some() {
                p.text(
                    Rect { y: panel.y + panel.height - px(48.), width: field.width - px(120.), ..info },
                    "Loading models…",
                    Style::Note,
                    Align::Start,
                    muted,
                );
            }
            if !m.provider.custom() && m.models.is_empty() && m.loading.is_none() && m.login.is_none() {
                let r = Rect { y: panel.y + panel.height - px(48.), height: px(32.), width: field.width - px(118.), ..field };
                p.text(r, "CLI default", Style::Note, if narrow { Align::Start } else { Align::End }, muted);
            }
        }
        for &(action, r) in &self.controls {
            let hot = m.hover == Some(action);
            match action {
                Action::Back | Action::Close => {
                    if hot {
                        p.fill(r, 7., c.focus);
                    }
                    p.icon(r, Icon::Close, if hot { c.label } else { muted });
                }
                Action::Separate => {
                    if hot { p.fill(r, 6., c.focus); }
                    let size=px(14.);
                    let mark=Rect { x: r.x+px(6.), y: r.y+(r.height-size)/2, width:size, height:size };
                    if m.separate {
                        p.fill(mark,4.,tint(if theme.is_dark(){[59,116,211]}else{[39,91,190]},255));
                        p.text(mark,"✓",Style::Title,Align::Center,[255;3]);
                    } else {
                        p.fill(mark,4.,tint(muted,184));
                        p.fill(p.inset(mark,1.,1.),3.,tint(c.card,255));
                    }
                    p.text(Rect{x:r.x+px(27.),width:r.width-px(27.),..r},"New tab",Style::Title,Align::Start,if m.separate {accent} else {c.label});
                }
                Action::Ask | Action::Task => {
                    if action == Action::Ask {
                        p.fill(p.inset(Rect { width: px(124.), ..r }, -2., -2.), 9., c.group);
                    }
                    let active = m.task == (action == Action::Task);
                    if active || hot {
                        p.fill(r, 7., if active { tint(c.chosen, 255) } else { c.focus });
                    }
                    p.text(
                        r,
                        if action == Action::Ask { "Ask" } else { "Task" },
                        Style::Title,
                        Align::Center,
                        if active { c.label } else { muted },
                    );
                }
                Action::Model | Action::Effort | Action::Retry => {
                    let label = match action {
                        Action::Model => m.models[m.chosen].label.clone(),
                        Action::Effort => format!("Effort · {}", effort_label(&m.effort)),
                        _ if m.login.is_some() => "Sign-in required · Retry".into(),
                        _ => "List unavailable · Retry".into(),
                    };
                    p.fill(r, 8., if hot { c.focus } else { c.group });
                    let inner = p.inset(r, 10., 0.);
                    let arrow = action != Action::Retry;
                    p.text(
                        Rect { width: inner.width - if arrow { px(16.) } else { 0 }, ..inner },
                        &label,
                        Style::Message,
                        Align::Start,
                        c.label,
                    );
                    if arrow {
                        p.icon(Rect { x: r.x + r.width - px(24.), width: px(18.), ..r }, Icon::Down, muted);
                    }
                }
                Action::Send => {
                    let enabled = !draft.field.value.trim().is_empty() && m.ready();
                    p.fill(r, 8., if enabled { tint(c.label, if hot { 215 } else { 255 }) } else { c.focus });
                    let title = if m.waiting.is_some() {
                        "Sending…"
                    } else if m.task {
                        "Assign  ↵"
                    } else {
                        "Ask  ↵"
                    };
                    p.text(r, title, Style::Heading, Align::Center, if enabled { c.card } else { muted });
                }
                Action::Option(i) => {
                    let Some((_, id, label)) = self.options.iter().find(|o| o.0 == i) else { continue };
                    if self.options.get(m.picker.as_ref().unwrap().at.min(self.options.len() - 1)).is_some_and(|o| o.0 == i) {
                        p.fill(r, 7., c.focus);
                    } else if hot {
                        p.fill(r, 7., c.group);
                    }
                    let left = p.inset(r, 12., 0.);
                    let space = left.width - px(24.);
                    let detail = !m.levels() && id != label && space > px(355.);
                    p.text(Rect { width: if detail { space / 2 } else { space }, ..left }, label, Style::Title, Align::Start, c.label);
                    if detail {
                        p.text(Rect { x: left.x + space / 2, width: space / 2, ..left }, id, Style::Code, Align::End, muted);
                    }
                    if i == m.selected() {
                        p.text(left, "✓", Style::Heading, Align::End, accent);
                    }
                }
            }
        }
        caret
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft() -> FirstMessage {
        let mut m = FirstMessage::new(Provider { agent: "codex".into(), model: String::new() }, "/work");
        m.models = (0..18)
            .map(|i| Model {
                id: format!("model-{i}"),
                label: format!("Model {i}"),
                efforts: vec!["low".into(), "high".into()],
                default: "low".into(),
            })
            .collect();
        m
    }

    #[test]
    fn choosing_the_codex_default_clears_a_previous_override_on_this_connection_only() {
        let local = Connection::default();
        let other = Connection::default();
        let open = |route: &Connection| {
            let mut m = draft();
            let (tx, rx) = std::sync::mpsc::channel();
            tx.send(Catalog { models: std::mem::take(&mut m.models), sign_in: false }).unwrap();
            m.loading = Some(rx);
            assert!(m.refresh(route));
            m
        };
        local.remember_model("codex", "model-5@high".into());
        other.remember_model("codex", "model-2@low".into());
        let mut m = open(&local);
        assert_eq!(m.selection(), "model-5@high");
        m.act(Action::Model);
        m.filter("default");
        m.key(0x24, "");
        assert!(m.selection().is_empty() && m.level_label().is_none());
        assert_eq!(open(&local).selection(), "model-5@high");
        local.remember_model("codex", m.selection());
        assert!(open(&local).selection().is_empty());
        assert_eq!(open(&other).selection(), "model-2@low");
    }

    #[test]
    fn moving_the_pointer_up_a_scrolled_model_list_does_not_move_the_rows() {
        let mut m = draft();
        m.select_model(15);
        m.act(Action::Model);
        let layout = |m: &FirstMessage| Card::new((960, 600), 1., m);
        let (option, rect) = layout(&m).controls[2];
        m.point(Some(option));
        assert_eq!(layout(&m).hit(rect.x as f64 + 1., rect.y as f64 + 1.), Some(option));
        m.filter("MODEL-11");
        m.key(0x24, "");
        assert_eq!(m.selection(), "model-11@low");
        m.act(Action::Effort);
        m.key(0x7d, "");
        m.key(0x24, "");
        assert_eq!(m.selection(), "model-11@high");
    }

    #[test]
    fn sending_the_same_draft_after_a_lost_acknowledgement_reuses_its_key() {
        let mut m = draft();
        let q = crate::consult::Question { parent: 11, cwd: "/work".into(), agent: "codex".into(), text: "How?".into(), ..Default::default() };
        let first = m.prepare(q.clone()).unwrap();
        assert_eq!(m.prepare(q.clone()).unwrap().key, first.key);
        m.act(Action::Separate);
        let next = m.prepare(q.clone()).unwrap();
        assert_ne!(next.key, first.key);
        assert_eq!(m.prepare(q.clone()).unwrap().key, next.key);
        assert_ne!(m.prepare(crate::consult::Question {text: "Which?".into(), ..q}).unwrap().key, next.key);
    }

    #[test]
    fn the_smallest_window_has_room_for_typing_and_every_control() {
        let mut m = draft();
        for scale in [1.0_f64, 1.45, 1.75, 2.0] {
            let size = ((scale * 320.).round() as usize, (scale * 240.).round() as usize);
            for action in [Action::Ask, Action::Model, Action::Effort] {
                m.act(action);
                let card = Card::new(size, scale, &m);
                if action == Action::Ask {
                    assert!(card.field.height >= (scale * 32.).round() as i32);
                }
                for &(a, rect) in &card.controls {
                    assert!(rect.x >= 0 && rect.y >= 0 && rect.x + rect.width <= size.0 as i32 && rect.y + rect.height <= size.1 as i32);
                    assert_eq!(card.hit((rect.x + rect.width / 2) as f64, (rect.y + rect.height / 2) as f64), Some(a));
                }
                m.act(Action::Back);
            }
        }
    }
}

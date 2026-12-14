//! Settings values are directly selectable. Keep the arrows for quick
//! adjustments and use the same writes as the segmented controls.
use super::*;
use crate::app::card::{Paint, tint};
use desktop::window::{Key, modifiers};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Values {
    Light,
    Dark,
    Font,
    Size,
    Option,
}
impl Values {
    pub(super) fn for_row(previous: Control) -> Option<Self> {
        match previous {
            Control::LightPrevious | Control::LightNext => Some(Self::Light),
            Control::DarkPrevious | Control::DarkNext => Some(Self::Dark),
            Control::FontPrevious => Some(Self::Font),
            Control::SizeDown => Some(Self::Size),
            Control::OptionPrevious => Some(Self::Option),
            _ => None,
        }
    }
    pub(super) fn id(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::Font => "font",
            Self::Size => "size",
            Self::Option => "option",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Light => "Light theme",
            Self::Dark => "Dark theme",
            Self::Font => "Font",
            Self::Size => "Font size",
            Self::Option => {
                if cfg!(target_os = "linux") {
                    "Alt key"
                } else {
                    "Option key"
                }
            }
        }
    }
}

pub(super) struct Picker {
    kind: Values,
    rows: Vec<(String, String)>,
    current: usize,
    cursor: usize,
    filter: String,
}
impl Picker {
    fn items(&self) -> Vec<usize> {
        let q = self.filter.trim().to_lowercase();
        self.rows
            .iter()
            .enumerate()
            .filter_map(|(i, (label, value))| {
                (q.is_empty()
                    || label.to_lowercase().contains(&q)
                    || value.to_lowercase().contains(&q))
                .then_some(i)
            })
            .collect()
    }
}

impl SettingsScreen {
    pub(super) fn families(&mut self) -> &[String] {
        self.fonts.get_or_insert_with(|| {
            let mut fonts = desktop::font::monospaced_families().unwrap_or_default();
            fonts.retain(|font| !font.eq_ignore_ascii_case(settings::SYSTEM_FONT));
            fonts.insert(0, settings::SYSTEM_FONT.to_owned());
            fonts
        })
    }

    pub(super) fn open_values(&mut self, kind: Values, settings: &Settings) {
        let (rows, current): (Vec<_>, String) = match kind {
            Values::Light | Values::Dark => {
                let dark = kind == Values::Dark;
                let themes = theme::every()
                    .into_iter()
                    .filter(|t| t.is_dark() == dark)
                    .map(|t| (t.label().to_owned(), t.name.to_owned()))
                    .collect();
                (
                    themes,
                    if dark { self.chosen.1 } else { self.chosen.0 }
                        .name
                        .to_owned(),
                )
            }
            Values::Size => {
                let mut sizes: Vec<f64> = (6..=72).map(f64::from).collect();
                if !sizes.contains(&settings.font_size) {
                    sizes.push(settings.font_size);
                    sizes.sort_by(f64::total_cmp);
                }
                (
                    sizes
                        .into_iter()
                        .map(|v| (format!("{v} pt"), v.to_string()))
                        .collect(),
                    settings.font_size.to_string(),
                )
            }
            Values::Font => (
                self.families()
                    .iter()
                    .cloned()
                    .map(|s| (s.clone(), s))
                    .collect(),
                settings.font.clone(),
            ),
            Values::Option => (
                settings::OPTION_KEYS
                    .into_iter()
                    .map(|(key, value)| (option_label(key).to_owned(), value.to_owned()))
                    .collect(),
                settings::option_name(settings.option).to_owned(),
            ),
        };
        let current = rows
            .iter()
            .position(|(_, v)| v.eq_ignore_ascii_case(&current))
            .unwrap_or(0);
        self.picker = Some(Picker {
            kind,
            rows,
            current,
            cursor: current,
            filter: String::new(),
        });
        self.pressed = None;
        self.hover = None;
        self.wheel = 0.;
    }

    pub(super) fn pick(
        &mut self,
        index: usize,
        settings: &Settings,
    ) -> Option<(&'static str, String)> {
        let picker = self.picker.take()?;
        let (_, value) = picker.rows.get(index)?;
        self.hover = None;
        self.pressed = None;
        match picker.kind {
            Values::Size => Some(("font-size", value.clone())),
            Values::Option => Some(("option", value.clone())),
            Values::Font => Some(("font", value.clone())),
            Values::Light | Values::Dark => {
                let chosen = Theme::named(value)?;
                if chosen.is_dark() != (picker.kind == Values::Dark) {
                    return None;
                }
                if chosen.is_dark() {
                    self.chosen.1 = chosen;
                } else {
                    self.chosen.0 = chosen;
                }
                self.change(Control::Look(Self::look(settings)), settings)
            }
        }
    }

    fn px(&self, n: f64) -> i32 {
        (self.scale * n).round() as i32
    }
    fn capacity(&self) -> usize {
        ((self.card.height - self.px(126.)) / self.px(32.).max(1)).max(1) as usize
    }
    fn visible_choices(&self) -> (usize, usize) {
        let Some(p) = &self.picker else { return (0, 0) };
        let n = p.items().len();
        let count = self.capacity();
        let first = p
            .cursor
            .saturating_sub(count / 2)
            .min(n.saturating_sub(count));
        (first, (first + count).min(n))
    }
    fn page_bounds(&self) -> (bool, bool) {
        if let Some(p) = &self.picker {
            let (first, last) = self.visible_choices();
            (first > 0, last < p.items().len())
        } else {
            (
                self.offset > 0,
                self.offset + self.page_len < self.rows.len(),
            )
        }
    }
    pub(super) fn page_controls(&self, rows: &mut Vec<(Control, Rect)>) {
        let (earlier, later) = self.page_bounds();
        let w = self.px(49.);
        let gap = self.px(6.);
        let x = self.foot.x + self.foot.width - 2 * w - gap;
        let y = self.card.y + self.card.height - self.px(36.);
        for (a, x, on) in [
            (Control::Earlier, x, earlier),
            (Control::Later, x + w + gap, later),
        ] {
            if on {
                rows.push((
                    a,
                    Rect {
                        x,
                        y,
                        width: w,
                        height: self.px(28.),
                    },
                ));
            }
        }
    }
    pub(super) fn selected_choice(&self) -> Option<usize> {
        let p = self.picker.as_ref()?;
        p.items().get(p.cursor).copied()
    }

    pub(super) fn picker_controls(&self) -> Vec<(Control, Rect)> {
        let mut rows = vec![(
            Control::Back,
            Rect {
                x: self.foot.x,
                width: self.px(55.),
                ..self.done()
            },
        )];
        if self.selected_choice().is_some() {
            rows.push((Control::Apply, self.done()));
        }
        let Some(p) = &self.picker else { return rows };
        let (first, last) = self.visible_choices();
        let y = self.card.y + self.px(84.);
        for (at, id) in p.items()[first..last].iter().enumerate() {
            rows.push((
                Control::Pick(*id),
                Rect {
                    x: self.foot.x,
                    y: y + self.px(32.) * at as i32,
                    width: self.foot.width,
                    height: self.px(30.),
                },
            ));
        }
        self.page_controls(&mut rows);
        rows
    }

    fn position_rows(&mut self, idx: usize) {
        let next = idx.min(self.rows.len().saturating_sub(self.page_len));
        let delta = (self.offset as i32 - next as i32) * self.px(size::CLOSEST);
        for (_, r, _) in &mut self.rows {
            r.y += delta;
        }
        self.offset = next;
        self.hover = None;
        self.pressed = None;
    }

    pub(super) fn reveal_field(&mut self) {
        if let Some(field) = &self.typing
            && let Some(i) = self
                .rows
                .iter()
                .position(|(_, _, row)| matches!(row,Row::Field(c,..) if *c==field.field))
        {
            if i < self.offset {
                self.position_rows(i);
            } else if i >= self.offset + self.page_len {
                self.position_rows(i + 1 - self.page_len);
            }
        }
    }

    fn step(&mut self, by: isize) {
        self.pressed = None;
        self.hover = None;
        if let Some(p) = &mut self.picker {
            p.cursor = p
                .cursor
                .saturating_add_signed(by)
                .min(p.items().len().saturating_sub(1));
        } else if self.typing.is_none() {
            self.position_rows(self.offset.saturating_add_signed(by));
        }
    }

    pub(super) fn page(&mut self, down: bool) {
        let amount = if self.picker.is_some() {
            self.capacity()
        } else {
            self.page_len
        } as isize;
        self.step(if down { amount } else { -amount });
    }

    pub fn scroll(&mut self, dy: f64, precise: bool) {
        if dy == 0. || !dy.is_finite() {
            return;
        }
        self.wheel += if precise { -dy / 22. } else { -dy };
        let whole = self.wheel.trunc();
        self.wheel -= whole;
        if whole != 0. {
            self.step(whole as isize);
        }
    }

    pub fn filter_choices(&mut self, text: &str) -> bool {
        let Some(p) = &mut self.picker else {
            return false;
        };
        p.filter.extend(
            text.chars()
                .filter(|c| !c.is_control())
                .take(72usize.saturating_sub(p.filter.chars().count())),
        );
        p.cursor = 0;
        self.pressed = None;
        self.hover = None;
        true
    }
    pub fn choice_key(&mut self, key: &Key) -> Option<Action> {
        let picker = self.picker.is_some();
        if self.typing.is_some() {
            return None;
        }
        if key.composing {
            return picker.then_some(Action::None);
        }
        match key.code {
            0x35 if picker => {
                if !key.repeat {
                    self.picker = None;
                    self.hover = None;
                    self.pressed = None;
                }
            }
            0x24 | 0x4c if picker => {
                let p = self.picker.as_ref()?;
                if !key.repeat
                    && let Some(&id) = p.items().get(p.cursor)
                {
                    return Some(Action::Use(Control::Pick(id)));
                }
            }
            0x33 if picker => {
                let p = self.picker.as_mut()?;
                p.filter.pop();
                p.cursor = 0;
            }
            0x7e => self.step(-1),
            0x7d => self.step(1),
            0x74 | 0x79 => self.page(key.code == 0x79),
            0x30 if picker => self.step(if key.modifiers & modifiers::SHIFT != 0 {
                -1
            } else {
                1
            }),
            _ if picker => {
                if key.modifiers & modifiers::COMMAND == 0 {
                    self.filter_choices(&key.text);
                }
            }
            _ => return None,
        }
        Some(Action::Redraw)
    }
}

impl SettingsScreen {
    pub(super) fn draw_pages(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let mut rows = vec![];
        self.page_controls(&mut rows);
        let mut paint = Paint {
            marks,
            scale: self.scale,
        };
        for (a, r) in rows {
            let over = self.hover == Some(Hit::Button(a));
            paint.fill(
                r,
                7.,
                if over {
                    theme.chrome.tile
                } else {
                    theme.chrome.group
                },
            );
            paint.text(
                r,
                if a == Control::Earlier {
                    "Prev"
                } else {
                    "Next"
                },
                Style::Title,
                Align::Center,
                theme.chrome.label,
            );
        }
    }
    pub(super) fn draw_picker(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let Some(choice) = &self.picker else { return };
        let mut p = Paint {
            marks,
            scale: self.scale,
        };
        let c = theme.chrome;
        let accent = theme.status_label("working");
        let title = Rect {
            x: self.card.x + self.px(76.),
            width: self.card.width - self.px(152.),
            ..self.done()
        };
        p.text(
            title,
            choice.kind.label(),
            Style::Heading,
            Align::Center,
            c.label,
        );
        let field = Rect {
            x: self.foot.x,
            y: self.card.y + self.px(45.),
            width: self.foot.width,
            height: self.px(31.),
        };
        p.fill(field, 8., c.group);
        p.icon(
            Rect {
                width: self.px(28.),
                ..field
            },
            crate::app::icons::Icon::Search,
            c.secondary,
        );
        p.text(
            Rect {
                x: field.x + self.px(30.),
                width: field.width - self.px(38.),
                ..field
            },
            if choice.filter.is_empty() {
                "Type to filter…"
            } else {
                &choice.filter
            },
            Style::Entry,
            Align::Start,
            if choice.filter.is_empty() {
                c.secondary
            } else {
                c.label
            },
        );
        let items = choice.items();
        let selected = items.get(choice.cursor);
        for (action, r) in self.picker_controls() {
            let hover = self.hover == Some(Hit::Button(action));
            match action {
                Control::Back | Control::Apply => {
                    p.fill(r, 7., if hover { c.tile } else { c.group });
                    p.text(
                        r,
                        if action == Control::Back {
                            "‹  Back"
                        } else {
                            "Apply"
                        },
                        Style::Title,
                        Align::Center,
                        accent,
                    );
                }
                Control::Pick(index) => {
                    if selected == Some(&index) {
                        p.fill(r, 7., tint(accent, 35));
                    } else if hover {
                        p.fill(r, 7., c.group);
                    }
                    if index == choice.current {
                        p.text(
                            Rect {
                                width: self.px(27.),
                                ..r
                            },
                            "✓",
                            Style::Title,
                            Align::Center,
                            accent,
                        );
                    }
                    let mut left = r.x + self.px(28.);
                    let (label, value) = &choice.rows[index];
                    if matches!(choice.kind, Values::Light | Values::Dark)
                        && let Some(t) = Theme::named(value)
                    {
                        let tile = Rect {
                            x: left,
                            y: r.y + self.px(5.),
                            width: self.px(28.),
                            height: self.px(20.),
                        };
                        p.fill(tile, 5., c.edge);
                        p.fill(p.inset(tile, 1., 1.), 4., tint(t.background, 255));
                        p.text(tile, "Aa", Style::Caption, Align::Center, t.foreground);
                        left += self.px(37.);
                    }
                    p.text(
                        Rect {
                            x: left,
                            width: r.x + r.width - left - self.px(5.),
                            ..r
                        },
                        label,
                        Style::Entry,
                        Align::Start,
                        if index == choice.current {
                            accent
                        } else {
                            c.label
                        },
                    );
                }
                _ => {}
            }
        }
        if items.is_empty() {
            p.text(
                Rect {
                    y: field.y + self.px(45.),
                    ..field
                },
                "No matching options",
                Style::Entry,
                Align::Center,
                c.secondary,
            );
        }
        let (first, last) = self.visible_choices();
        let status = if items.is_empty() {
            "Clear your search".into()
        } else {
            format!("{}–{} of {}", first + 1, last, items.len())
        };
        let y = self.card.y + self.card.height - self.px(37.);
        p.text(
            Rect {
                x: field.x,
                y,
                width: field.width - self.px(114.),
                height: self.px(29.),
            },
            &status,
            Style::Note,
            Align::Start,
            c.secondary,
        );
        self.draw_pages(theme, marks);
    }
}

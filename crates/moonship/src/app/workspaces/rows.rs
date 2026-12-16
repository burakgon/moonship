//! The rows to choose from: folders, projects, branches and programs.
use super::layout::{Canvas, branch, compact_path, rect, shorten};
use super::*;
use crate::app::{card::tint, glyphs::Style, icons::Icon, renderer::{Align, Mark}, sidebar::Rect, text_field::visible};

pub(super) struct Rows<'a, 'b> {
    pub t: &'a mut Canvas<'b>,
    pub p: Option<&'a Project>,
    pub live: &'a Running,
    pub ui: &'a Workspaces,
    pub bar: &'a Bar,
    pub list: Rect,
    pub offset: i32,
    pub height: i32,
}
impl Rows<'_, '_> {
    pub fn draw(&mut self, actions: &[Action]) {
        use Action::*;
        let t = &mut self.t;
        let c = t.theme.chrome;
        let scale = t.p.scale;
        let px = |n: f64| (n * scale).round() as i32;
        let list = self.list;
        let full = list.width;
        let height = self.height;
        let narrow = full < px(440.);
        let total = actions.len() as i32 * height;
        let right = list.x + list.width - px(6.);
        let active = self.ui.at.min(actions.len().saturating_sub(1));
        let agents = self.ui.agents(self.bar);
        if list.height == 0 {
            return;
        }
        t.p.marks.push(Mark::Clip(Some(list)));
        for (i, &a) in actions
            .iter()
            .enumerate()
            .skip((self.offset / height) as usize)
        {
            let top = list.y + i as i32 * height - self.offset;
            if top >= list.y + list.height {
                break;
            }
            let item = rect(list.x, top, right - list.x, height);
            let crop = |r: Rect| {
                let y = r.y.max(list.y);
                rect(
                    r.x,
                    y,
                    r.width,
                    (r.y + r.height).min(list.y + list.height) - y,
                )
            };
            let mut color = c.status[1];
            let mut extra = None;
            let picked = if self.ui.chosen(self.bar, a) { "Selected" } else { "" };
            let (name, detail, icon, side): (String, String, Icon, String) = match a {
                Row(j) => {
                    let Some(p) = self.p else { continue };
                    let entry = &p.checkouts[j];
                    let rows = self.live.at(j);
                    let jump = self.live.first(j, self.ui.id);
                    let blocked = rows.iter().any(|s| s.waiting());
                    let working = rows.iter().any(|s| s.status == "working");
                    if entry.missing {
                        color = c.status[4]
                    } else if blocked {
                        color = c.status[2]
                    } else if working {
                        color = c.status[1]
                    } else if !rows.is_empty() {
                        color = if t.theme.is_dark() {
                            [98, 205, 153]
                        } else {
                            [21, 125, 80]
                        }
                    } else {
                        color = c.secondary
                    }
                    let info = if entry.missing {
                        "Missing".to_string()
                    } else if blocked {
                        "Needs you".into()
                    } else if entry.current && jump == Some(self.ui.id) {
                        "Current".into()
                    } else if rows.is_empty() {
                        "Open".into()
                    } else if rows.len() == 1 {
                        "Switch".into()
                    } else {
                        format!("{} sessions", rows.len())
                    };
                    if !entry.missing {
                        extra = Some(More(j))
                    }
                    let mut detail = compact_path(
                        &shorten(&entry.path, p),
                        full - px(if narrow {
                            184.
                        } else if entry.main || entry.locked {
                            285.
                        } else {
                            206.
                        }),
                        scale,
                    );
                    if narrow && entry.locked {
                        detail = "Locked".into()
                    } else if entry.locked {
                        detail = format!("Locked  ·  {detail}")
                    } else if entry.main && !narrow {
                        detail = format!("Main folder  ·  {detail}")
                    }
                    (branch(entry), detail, Icon::Branch, info)
                }
                Take(j) => {
                    let choice = &self.ui.choices[j];
                    let room = full - px(if narrow { 150. } else { 170. });
                    (
                        visible(&choice.label),
                        compact_path(&visible(&self.bar.abbreviate(&choice.folder)), room, scale),
                        if choice.git { Icon::Branch } else { Icon::Folder },
                        picked.into(),
                    )
                }
                Share => {
                    let room = full - px(if narrow { 215. } else { 260. });
                    let path = compact_path(&visible(&self.bar.abbreviate(&self.ui.folder)), room, scale);
                    ("This folder".into(), format!("Shared files  ·  {path}"), Icon::Folder, picked.into())
                }
                Choose(j) => {
                    let Some(b) = self.p.and_then(|p| p.bases.get(j)) else { continue };
                    (visible(&b.name), format!("{}  ·  {}", b.detail, b.short), Icon::Branch, picked.into())
                }
                Use(j) | Start(j) => {
                    let title = j.checked_sub(1).map_or("Terminal", |j| agents.get(j).map_or("Agent", |a| a.title()));
                    let start = matches!(a, Start(_));
                    let detail = if start {
                        "Start a new session here"
                    } else if j == 0 {
                        "Open a shell"
                    } else {
                        "Start this agent"
                    };
                    (
                        title.into(),
                        detail.into(),
                        if j == 0 { Icon::Prompt } else { Icon::Agent },
                        if start { "New" } else { picked }.into(),
                    )
                }
                Select(id) => {
                    let Page::Sessions(j) = self.ui.page else {
                        continue;
                    };
                    let Some(s) = self.live.at(j).iter().find(|s| s.terminal == id) else {
                        continue;
                    };
                    let detail = match s.status.as_str() {
                        "blocked" => {
                            color = c.status[2];
                            "Waiting for you"
                        }
                        "working" => "Working",
                        "done" => "Finished",
                        "error" => "Needs attention",
                        _ => "Running session",
                    };
                    (
                        visible(&s.title),
                        detail.into(),
                        if s.status.is_empty() {
                            Icon::Prompt
                        } else {
                            Icon::Agent
                        },
                        if id == self.ui.id {
                            "Current"
                        } else {
                            "Switch"
                        }
                        .into(),
                    )
                }
                _ => continue,
            };
            let selected = self.ui.hover == Some(a) || extra.is_some() && self.ui.hover == extra;
            let focus = i == active;
            let band = t.p.inset(item, 0., 2.);
            if selected || focus {
                t.p.fill(
                    band,
                    10.,
                    if selected {
                        c.tile
                    } else {
                        tint(c.status[1], 23)
                    },
                )
            }
            let more = extra.map(|a| {
                (
                    a,
                    rect(
                        right - px(39.),
                        top + (height - px(32.)) / 2,
                        px(32.),
                        px(32.),
                    ),
                )
            });
            let back = more.map_or(right - px(13.), |(_, r)| r.x - px(6.));
            let status = if side.is_empty() || full < px(280.) {
                0
            } else if narrow {
                px(74.)
            } else {
                px(93.)
            };
            let tile = rect(
                item.x + px(10.),
                top + (height - px(31.)) / 2,
                px(31.),
                px(31.),
            );
            t.p.fill(tile, 9., tint(color, 30));
            t.p.icon(tile, icon, color);
            let lead = tile.x + tile.width + px(11.);
            let title = rect(
                lead,
                top + (height - px(37.)) / 2,
                back - lead - status,
                px(19.),
            );
            t.p.text(title, &name, Style::Heading, Align::Start, c.label);
            t.p.text(
                Rect {
                    y: title.y + px(19.),
                    height: px(17.),
                    ..title
                },
                &detail,
                Style::Note,
                Align::Start,
                c.secondary,
            );
            if status > 0 {
                t.p.text(
                    rect(back - status, top, status, height),
                    &side,
                    Style::Caption,
                    Align::End,
                    color,
                )
            }
            let end = more.map_or(right, |(_, r)| r.x);
            t.hit(
                a,
                crop(Rect {
                    width: end - item.x,
                    ..item
                }),
            );
            if let Some((button, r)) = more {
                if t.hover == Some(button) {
                    t.p.fill(r, 8., tint(c.label, 26))
                }
                t.p.icon(r, Icon::More, c.label);
                t.hit(button, crop(r))
            }
        }
        t.p.marks.push(Mark::Clip(None));
        if total > list.height {
            let high = (list.height as f64 * list.height as f64 / total as f64).round() as i32;
            let high = high.max(px(18.)).min(list.height);
            let y = list.y
                + (self.offset as f64 * (list.height - high) as f64 / (total - list.height) as f64)
                    .round() as i32;
            t.p.fill(
                rect(right + px(3.), y, px(3.), high),
                2.,
                tint(c.secondary, 102),
            )
        }
    }
}

impl Rows<'_, '_> {
    pub fn folders(&mut self, actions: &[Action], places: &super::Folders) {
        let list = self.list;
        let t = &mut self.t;
        let c = t.theme.chrome;
        let scale = t.p.scale;
        let px = |n: f64| (n * scale).round() as i32;
        let height = self.height;
        t.p.marks.push(Mark::Clip(Some(list)));
        for (i, &a) in actions
            .iter()
            .enumerate()
            .skip((self.offset / height) as usize)
        {
            let y = list.y + i as i32 * height - self.offset;
            if y >= list.y + list.height {
                break;
            }
            let Action::Folder(index) = a else { continue };
            let (name, project) = &places.items[index];
            let r = rect(list.x, y, list.width - px(5.), height);
            let row = t.p.inset(r, 0., 2.);
            let hit = rect(
                r.x,
                y.max(list.y),
                r.width,
                (y + height).min(list.y + list.height) - y.max(list.y),
            );
            if t.hover == Some(a) || self.ui.at == i {
                t.p.fill(
                    row,
                    9.,
                    if t.hover == Some(a) {
                        c.tile
                    } else {
                        tint(c.status[1], 24)
                    },
                )
            }
            let icon = rect(r.x + px(8.), y + (height - px(32.)) / 2, px(32.), px(32.));
            let color = if *project && t.theme.is_dark() {
                [128, 206, 173]
            } else if *project {
                [31, 112, 91]
            } else {
                c.status[1]
            };
            t.p.fill(icon, 9., tint(color, 26));
            t.p.icon(
                icon,
                if *project { Icon::Branch } else { Icon::Folder },
                color,
            );
            let w = if *project { px(80.) } else { 0 };
            t.p.text(
                rect(r.x + px(51.), y, r.width - px(86.) - w, height),
                &visible(name),
                Style::Heading,
                Align::Start,
                c.label,
            );
            if *project {
                t.p.text(
                    rect(r.x + r.width - w - px(38.), y, w, height),
                    "Git project",
                    Style::Note,
                    Align::End,
                    color,
                )
            }
            t.p.icon(
                rect(r.x + r.width - px(30.), y, px(24.), height),
                Icon::Right,
                c.secondary,
            );
            t.hit(a, hit);
        }
        t.p.marks.push(Mark::Clip(None));
        let total = actions.len() as f64 * height as f64;
        if total > list.height as f64 {
            let high = ((list.height as f64).powi(2) / total).round() as i32;
            let high = high.max(px(18.)).min(list.height);
            let y = list.y
                + (self.offset as f64 * (list.height - high) as f64 / (total - list.height as f64))
                    .round() as i32;
            t.p.fill(
                rect(list.x + list.width - px(3.), y, px(3.), high),
                2.,
                tint(c.secondary, 102),
            )
        }
    }
}

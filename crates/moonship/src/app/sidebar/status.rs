//! One status line for the active computer. Keep the route and any
//! reported work visible first. A narrow window drops the path first.
use super::*;
use crate::app::card::Paint;
use std::fmt::Write as _;

pub(super) struct Context<'a> {
    area: Rect,
    host: Option<(&'a str, Rect)>,
    workspace: Option<(&'a str, Rect)>,
    branch: Option<(&'a str, Rect)>,
    path: Option<(&'a str, Rect)>,
    activity: Option<(usize, usize, Rect)>,
}

impl Bar {
    pub(super) fn status_line(&self) -> Option<Context<'_>> {
        let area = self.status_bar()?;
        let px = |n: f64| (self.scale * n).round() as i32;
        let mut left = self.side() + px(6.);
        let mut right = area.width - px(if self.inspector().is_some() { 8. } else { 190. });
        let id = self.focus();
        let computer = self.machines.computer();
        let host = if computer != "local" && right - left >= px(60.) {
            let width = px((computer.chars().count() as f64 * 7. + 37.).clamp(80., 189.)).min(right - left);
            let r = Rect { x: left, width, ..area };
            left += width + px(5.);
            Some((computer, r))
        } else {
            None
        };
        let (waiting, running) = self.navigation_counts();
        let activity = if waiting + running > 0 {
            let width = px(if waiting > 0 && running > 0 { 188. } else { 106. });
            if right - left >= width {
                right -= width;
                Some((
                    waiting,
                    running,
                    Rect {
                        x: right,
                        width,
                        ..area
                    },
                ))
            } else {
                None
            }
        } else {
            None
        };
        let folder = id.and_then(|t| self.works_in(t));
        let workspace = id.and_then(|id| self.projects.workspace(id))
            .filter(|ws| ws.shared && right - left >= px(82.))
            .map(|ws| {
                let width = px((ws.name.chars().count() as f64 * 7. + 40.).clamp(84., 208.)).min(right - left);
                let r = Rect { x: left, width, ..area };
                left += width + px(5.);
                (ws.name.as_str(), r)
            });
        let branch = id
            .and_then(|id| self.projects.workspace(id))
            .filter(|ws| !ws.branch.is_empty() && right - left >= px(82.))
            .map(|ws| {
                let width = px((ws.branch.chars().count() as f64 * 7. + 40.).clamp(84., 228.)).min(right - left);
                let r = Rect { x: left, width, ..area };
                left += width + px(5.);
                (ws.branch.as_str(), r)
            });
        let path = folder.filter(|_| right - left >= px(75.)).map(|name| {
            (
                name,
                Rect {
                    x: left,
                    width: right - left,
                    ..area
                },
            )
        });
        Some(Context {
            area,
            workspace,
            host,
            branch,
            path,
            activity,
        })
    }

    pub(super) fn status_button(&self, x: f64, y: f64) -> Option<Button> {
        if y < f64::from(self.list_bottom()) {
            return None;
        }
        let ctx = self.status_line()?;
        if ctx.host.is_some_and(|(_, r)| r.contains(x, y)) {
            Some(Button::Computers)
        } else if ctx.branch.is_some_and(|(_, r)| r.contains(x, y)) {
            Some(Button::Tool(Tool::Workspaces))
        } else if ctx.activity.is_some_and(|(_, _, r)| r.contains(x, y)) {
            Some(Button::Tool(Tool::Agents))
        } else {
            None
        }
    }
}

impl Context<'_> {
    pub(super) fn describe(&self, text: &mut String) {
        if let Some((workspace, r)) = self.workspace {
            let _ = writeln!(text, "bar-info workspace {r} {workspace}");
        }
        if let Some((host, r)) = self.host {
            let _ = writeln!(text, "bar-info host {r} {host}");
        }
        if let Some((branch, r)) = self.branch {
            let _ = writeln!(text, "bar-info branch {r} {branch}");
        }
        if let Some((waiting, working, r)) = self.activity {
            let _ = writeln!(text, "bar-info activity {r} {waiting} {working}");
        }
    }
    pub(super) fn draw(&self, bar: &Bar, p: &mut Paint<'_, '_>, theme: &Theme) {
        let c = &theme.chrome;
        let px = |n: f64| (n * bar.scale).round() as i32;
        p.fill(
            Rect {
                height: px(0.5).max(1),
                ..self.area
            },
            0.,
            c.rule,
        );
        let mut item = |r: Rect, icon: Icon, label: &str, ink: Rgb, link: bool| {
            let hover = link && bar.pointer.is_some_and(|(x, y)| r.contains(x, y));
            if hover {
                p.fill(r, 4., c.tile);
            }
            p.icon(Rect { width: px(23.), ..r }, icon, ink);
            p.text(
                Rect {
                    x: r.x + px(25.),
                    width: r.width - px(29.),
                    ..r
                },
                label,
                Style::Note,
                Align::Start,
                if hover { c.label } else { c.secondary },
            );
        };
        if let Some((host, r)) = self.host {
            item(r, Icon::Server, host, c.status[1], true);
        }
        if let Some((name, r)) = self.workspace {
            item(r, Icon::Workspace, name, c.secondary, false);
        }
        if let Some((branch, r)) = self.branch {
            item(r, Icon::Branch, branch, c.secondary, true);
        }
        if let Some((folder, r)) = self.path {
            item(r, Icon::Folder, &bar.abbreviate(folder), c.secondary, false);
        }
        if let Some((waiting, running, r)) = self.activity {
            let label = match (waiting, running) {
                (0, n) => format!("{n} running"),
                (n, 0) => format!("{n} waiting"),
                (w, n) => format!("{w} waiting  ·  {n} running"),
            };
            item(r, Icon::Agent, &label, c.status[if waiting > 0 { 2 } else { 1 }], true);
        }
    }
}

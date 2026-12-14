//! Fixed destinations above the terminal tree. Never base hit areas on
//! the number of agents, open projects, connection state or hover.
use super::{Bar, Button, Icon, Mark, Rect, Style, Theme, size};
use crate::app::{
    card::{Paint, tint},
    menus::Command,
    renderer::Align,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Agents,
    NewAgent,
    Workspaces,
    Files,
    Changes,
    Servers,
    Ports,
    Settings,
    Phone,
}

impl Tool {
    pub fn command(self) -> Command {
        match self {
            Self::Agents => Command::AgentInbox,
            Self::NewAgent => Command::NewTask,
            Self::Workspaces => Command::Workspaces,
            Self::Files => Command::OpenFile,
            Self::Changes => Command::Review,
            Self::Servers => Command::DevelopmentServers,
            Self::Ports => Command::ForwardedPorts,
            Self::Settings => Command::Settings,
            Self::Phone => Command::PairPhone,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Agents => "Agents",
            Self::NewAgent => "New task",
            Self::Workspaces => "Workspaces",
            Self::Files => "Files",
            Self::Changes => "Changes",
            Self::Servers => "Servers",
            Self::Ports => "Ports",
            Self::Settings => "Settings",
            Self::Phone => "Connect phone",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            Self::Agents => "View agents, reply to questions and review results",
            Self::NewAgent => "Ask a question or start a new task in this project",
            Self::Workspaces => "Switch folders, branches and worktrees",
            Self::Files => "Find or edit a project file",
            Self::Changes => "Review changes and give feedback to an agent",
            Self::Servers => "Preview a running development server",
            Self::Ports => "Manage forwarded ports",
            Self::Settings => "Open Settings",
            Self::Phone => "Connect a phone with Moonship Direct",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::Agents => Icon::Agent,
            Self::NewAgent => Icon::Plus,
            Self::Workspaces => Icon::Workspace,
            Self::Files => Icon::Folder,
            Self::Changes => Icon::Branch,
            Self::Servers => Icon::Browser,
            Self::Ports => Icon::Ports,
            Self::Settings => Icon::Settings,
            Self::Phone => Icon::Phone,
        }
    }
}

pub(super) fn list_top(height: i32, scale: f64) -> i32 {
    let px = |n: f64| (scale * n).round() as i32;
    if height < px(300.) {
        return px(size::HEAD);
    }
    let rows = if height >= px(540.) {
        4
    } else if height >= px(408.) {
        3
    } else if height >= px(336.) {
        2
    } else {
        1
    };
    px(size::HEAD - 8.) + rows * px(32.) + px(14.)
}

pub(super) fn footer_tools(height: i32, scale: f64) -> i32 {
    (scale
        * if cfg!(target_os = "macos") || height < (300. * scale).round() as i32 {
            70.
        } else {
            34.
        })
    .round() as i32
}
impl Bar {
    pub(super) fn list_top(&self) -> i32 {
        list_top(self.size.1 as i32, self.scale)
    }

    pub(super) fn navigation(&self) -> impl Iterator<Item = (Button, Rect)> {
        use Tool::*;
        let px = |n: f64| (self.scale * n).round() as i32;
        let x = px(size::PAD);
        let w = self.side() - x * 2;
        let start = px(size::HEAD - 8.);
        let side = px(32.);
        let y = self.size.1 as i32 - px(45.);
        let height = side - px(2.);
        let row = |ix| Rect {
            x,
            y: start + side * ix,
            width: w,
            height,
        };
        let half = |ix, second| {
            let mut r = row(ix);
            let mid = (w - px(4.)) / 2;
            if second {
                r.x += mid + px(4.);
                r.width -= mid + px(4.);
            } else {
                r.width = mid;
            }
            r
        };
        let last = |ix| Rect {
            x: x + w - px(32.) - ix * px(36.),
            y,
            width: px(32.),
            height: px(35.),
        };
        let available = |r: Rect| r.y + height <= self.list_top() - px(9.);
        let first = Rect {
            width: w - side - px(3.),
            ..row(0)
        };
        let plus = Rect {
            x: x + w - side,
            width: side,
            ..row(0)
        };
        let compact = self.size.1 < px(408.) as usize;
        let collapsed = self.size.1 < px(336.) as usize;
        let narrow = compact && !collapsed;
        let shown = !self.shelved();
        let tiny = self.size.1 < px(300.) as usize;
        [
            (Agents, if tiny { last(1) } else { first }, true),
            (NewAgent, plus, !tiny),
            (Workspaces, row(1), !compact),
            (Files, half(if narrow { 1 } else { 2 }, false), !collapsed),
            (Changes, half(if narrow { 1 } else { 2 }, true), !collapsed),
            (Servers, half(3, false), available(row(3))),
            (Ports, half(3, true), available(row(3))),
            (Settings, last(0), y >= self.list_top()),
            (
                Phone,
                last(1),
                cfg!(target_os = "macos") && y >= self.list_top() && !tiny,
            ),
        ]
        .into_iter()
        .filter_map(move |(tool, r, include)| {
            (shown && include && r.width > 0 && r.y + r.height <= self.size.1 as i32)
                .then_some((Button::Tool(tool), r))
        })
    }

    fn navigation_counts(&self) -> (usize, usize) {
        let (mut waiting, mut active) = self.machines.agent_counts();
        for facts in self.facts.values() {
            if facts.exited.is_some() {
                continue;
            }
            match facts.attention_status() {
                "blocked" | "error" => waiting += 1,
                "working" => active += 1,
                _ => {}
            }
        }
        (waiting, active)
    }

    pub(super) fn navigation_marks(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let c = &theme.chrome;
        let scale = self.scale;
        let px = |v: f64| (v * scale).round() as i32;
        let mut p = Paint { marks, scale };
        let tint_color = if theme.is_dark() {
            [154, 190, 255]
        } else {
            [37, 86, 174]
        };
        let mut y = 0;
        for (button, r) in self.navigation() {
            let Button::Tool(tool) = button else { continue };
            let hover = self.pointer.is_some_and(|(x, y)| r.contains(x, y));
            let active = self.section == Some(tool);
            if active {
                p.fill(r, 7., tint(tint_color, 32));
            } else if hover {
                p.fill(r, 7., c.tile);
            }
            let fg = if active { tint_color } else { c.label };
            let ink = if hover || active { fg } else { c.secondary };
            if r.width <= px(36.) {
                p.icon(
                    r,
                    tool.icon(),
                    if tool == Tool::NewAgent {
                        tint_color
                    } else {
                        ink
                    },
                );
                continue;
            }
            let icon_width = px(if r.width < px(104.) { 25. } else { 31. });
            let mut end = r.x + r.width - px(5.);
            if tool == Tool::Agents {
                let (waiting, working) = self.navigation_counts();
                let (amount, label, color) = if waiting > 0 {
                    (waiting, "waiting", c.status[2])
                } else {
                    (working, "running", tint_color)
                };
                if amount > 0 {
                    let short = amount >= 100 || r.width < px(171.);
                    let w = px(if short { 34. } else { 80. });
                    let count = if amount > 999 {
                        "999+".into()
                    } else if short {
                        amount.to_string()
                    } else {
                        format!("{amount} {label}")
                    };
                    let badge = Rect {
                        x: end - w,
                        y: r.y + (r.height - px(21.)) / 2,
                        width: w,
                        height: px(21.),
                    };
                    p.fill(badge, 6., tint(color, 27));
                    p.text(badge, &count, Style::Note, Align::Center, color);
                    end -= w + px(4.);
                }
            }
            p.icon(
                Rect {
                    width: icon_width,
                    ..r
                },
                tool.icon(),
                if tool == Tool::Agents {
                    tint_color
                } else {
                    ink
                },
            );
            p.text(
                Rect {
                    x: r.x + icon_width,
                    width: end - r.x - icon_width,
                    ..r
                },
                tool.label(),
                Style::Entry,
                Align::Start,
                fg,
            );
            y = y.max(r.y + r.height);
        }
        if y > 0 {
            let left = px(size::PAD + 6.);
            p.fill(
                Rect {
                    x: left,
                    y: (y + self.list_top()) / 2,
                    width: self.side() - left * 2,
                    height: px(0.5).max(1),
                },
                0.,
                c.rule,
            );
        }
    }
}

impl Bar {
    pub(super) fn row_subtitle(&self, id: u32) -> &str {
        let message = self.message(id);
        let Some(facts) = self
            .agent(id)
            .filter(|f| f.conversation && !message.is_empty() && f.questions == 0)
        else {
            return message;
        };
        match facts.status.as_str() {
            "blocked" => "Waiting for your reply",
            "working" if message.starts_with("Task · ") => "Working on your task",
            "working" => "Finding an answer",
            "done" if message.starts_with("Task · ") => "Task complete",
            "done" => "Answer ready",
            "error" => "Review the error",
            "idle" => "Stopped",
            _ => message,
        }
    }
}

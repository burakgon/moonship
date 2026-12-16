//! A Tasks visit is bound to the workspace chosen when opening the page.
//! Even if a terminal closes, an action must never follow focus to a new repo.
use super::layout::rect;
use super::*;
use crate::app::multiline;
use std::collections::{HashMap, HashSet};

#[cfg(test)]
mod tests;

fn repo_name(repo: &str) -> bool {
    let Some((owner, name)) = repo.split_once('/') else {
        return false;
    };
    (1..=39).contains(&owner.len())
        && !owner.starts_with('-')
        && !owner.ends_with('-')
        && owner.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && (1..=100).contains(&name.len())
        && !matches!(name, "." | "..")
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

fn github_url(repo: &str, kind: &str, number: u32) -> Option<String> {
    if !repo_name(repo) || !(1..=i32::MAX as u32).contains(&number) {
        return None;
    }
    let path = match kind {
        "issue" => "issues",
        "pr" => "pull",
        _ => return None,
    };
    Some(format!("https://github.com/{repo}/{path}/{number}"))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Intent {
    Select,
    New,
    Browse,
    Link,
    Unlink,
    Change,
    Confirm,
    Cancel,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Filter {
    #[default]
    All,
    Issues,
    Pulls,
    Linked,
}

#[derive(Default)]
pub(super) struct Tasks {
    pub terminal: Option<u32>,
    workspace: Option<String>,
    requested: bool,
    pub filter: Filter,
    pub status: Option<&'static str>,
    // A repository is chosen on this computer, even if all its
    // Terminals are closed. Keep the task query when cancelling.
    prior_query: Option<TextField>,
    repo: String,
    items: Vec<Item>,
    selected: Option<u32>,
    reveal: Option<String>,
    confirming: Option<u32>,
}

struct Item {
    number: u32,
    pr: bool,
    title: String,
    state: String,
    url: String,
    author: String,
}

struct IssueChange {
    target: &'static str,
    label: &'static str,
    short: &'static str,
}

impl Item {
    // Both widths and the confirmed request describe the same transition.
    fn change(&self) -> IssueChange {
        if self.state == "open" {
            IssueChange { target: "closed", label: "Close issue", short: "Close…" }
        } else {
            IssueChange { target: "open", label: "Reopen issue", short: "Reopen…" }
        }
    }
}

// An owner/repo is one token. Prefer a real separator to a word cut in
// half, without losing any characters or making the following row overflow.
fn repository_lines(repo: &str, room: f64) -> Vec<&str> {
    let mut rows = multiline::wrap(repo, room, multiline::width);
    for i in (1..rows.len()).rev() {
        let left = rows[i - 1].clone();
        let end = rows[i].end;
        let middle = (left.start + end) / 2;
        for (at, _) in repo[left.clone()].rmatch_indices(['/', '-', '_', '.']) {
            let cut = left.start + at + 1;
            if multiline::width(&repo[cut..end]) > room {
                break;
            }
            rows[i - 1].end = cut;
            rows[i].start = cut;
            if cut <= middle {
                break;
            }
        }
    }
    rows.into_iter().map(|row| &repo[row]).collect()
}

impl Tasks {
    pub fn picking(&self) -> bool {
        self.prior_query.is_some()
    }

    pub fn empty(&self) -> bool {
        !self.picking() && self.items.is_empty()
    }

    pub fn cancel_confirmation(&mut self) {
        self.confirming = None;
    }
    pub fn clear_selection(&mut self) {
        self.selected = None;
        self.reveal = None;
        self.confirming = None;
    }

    pub fn reload(&mut self) {
        self.requested = false;
        self.confirming = None;
        if let Some(selected) = self.selected.take() {
            self.reveal = Some(format!("{}#{selected}", self.repo));
        }
        self.items.clear();
        self.repo.clear();
    }

    pub fn load(&mut self, body: &str) -> Result<(), String> {
        let (repo, items) = Self::decode(body)
            .ok_or("Could not verify the GitHub task details. Refresh to try again.")?;
        self.repo = repo;
        self.items = items;
        if let Some(link) = self.reveal.take() {
            self.selected = self.items.iter().find_map(|it| {
                let full = format!("{}#{}", self.repo, it.number);
                full.eq_ignore_ascii_case(&link).then_some(it.number)
            });
            if self.selected.is_none() {
                return Err(format!("{link} is outside this report. Check the repository and latest GitHub results."));
            }
        }
        Ok(())
    }

    fn decode(body: &str) -> Option<(String, Vec<Item>)> {
        let value = projects::read(body)?;
        let repo = projects::text(&value, "repo")?;
        github_url(&repo, "issue", 1)?;
        let array = projects::array(&value, "items")?;
        if array.len() > 200 {
            return None;
        }
        let mut numbers = HashSet::new();
        let items = array
            .iter()
            .map(|row| {
                let number = projects::number(body, row.get("number")?)?;
                let kind = projects::text(row, "kind")?;
                let pr = kind == "pr";
                let state = projects::text(row, "state")?;
                let url = github_url(&repo, &kind, number)?;
                if url != projects::text(row, "url")?
                    || !numbers.insert(number)
                    || !(matches!(state.as_str(), "open" | "closed")
                        || pr && matches!(state.as_str(), "merged" | "draft"))
                {
                    return None;
                }
                Some(Item {
                    number,
                    pr,
                    state,
                    url,
                    title: projects::text(row, "title")?,
                    author: projects::text(row, "author")?,
                })
            })
            .collect::<Option<_>>()?;
        Some((repo, items))
    }

    fn workspace<'a>(&self, bar: &'a Bar) -> Option<&'a Workspace> {
        let id = self.workspace.as_ref()?;
        bar.projects.workspaces.iter().find(|ws| ws.id == *id)
    }

    /// Show local links from this checkout's sibling worktrees too. If a
    /// task has multiple links, prefer this workspace, then one with a tab.
    fn links<'a>(&self, bar: &'a Bar, source: &Workspace) -> HashMap<u32, &'a Workspace> {
        let mut links: HashMap<u32, &Workspace> = HashMap::new();
        let rank = |ws: &Workspace| (ws.id == source.id, !ws.terminals.is_empty());
        for ws in &bar.projects.workspaces {
            if ws.root != source.root {
                continue;
            }
            let Some((repo, number)) = ws.issue.rsplit_once('#') else { continue };
            let Ok(n) = number.parse() else { continue };
            if repo.eq_ignore_ascii_case(&self.repo) && links.get(&n).is_none_or(|old| rank(ws) >= rank(old)) {
                links.insert(n, ws);
            }
        }
        links
    }

    pub fn subtitle(&self, bar: &Bar) -> String {
        if self.picking() {
            return "Choose a workspace".into();
        }
        match self.workspace(bar) {
            None => "Workspace".into(),
            Some(ws) if self.repo.is_empty() && ws.project == ws.name => ws.project.clone(),
            Some(ws) if self.repo.is_empty() => format!("{} · {}", ws.project, ws.name),
            Some(ws) => format!("{} · {}", self.repo, ws.name),
        }
    }

    pub fn tip(&self, n: u32, intent: Intent) -> Option<&str> {
        Some(match intent {
            Intent::Select => &self.items.iter().find(|it| it.number == n)?.title,
            Intent::Link => "Link to this workspace on this computer",
            Intent::Unlink => "Clear this workspace link on this computer",
            Intent::Browse => "Open in GitHub",
            Intent::New => "Create a separate workspace and link this task on this computer",
            Intent::Change => "Review this change before sending it to GitHub",
            _ => return None,
        })
    }

    fn matches<'a>(&'a self, filter: &str, links: &HashMap<u32, &Workspace>) -> Vec<&'a Item> {
        let q = filter.trim().to_lowercase();
        self.items
            .iter()
            .filter(|it| self.status.is_none_or(|state| it.state == state))
            .filter(|it| match self.filter {
                Filter::All => true,
                Filter::Issues => !it.pr,
                Filter::Pulls => it.pr,
                Filter::Linked => links.contains_key(&it.number),
            })
            .filter(|it| {
                q.is_empty()
                    || it.title.to_lowercase().contains(&q)
                    || it.author.to_lowercase().contains(q.trim_start_matches('@'))
                    || format!("#{}", it.number).contains(&q)
                    || it.state.contains(&q)
                    || links.get(&it.number).is_some_and(|ws| ws.matches(&q))
                    || if it.pr {
                        "pull request".contains(&q) || q == "pr"
                    } else {
                        "issue".contains(&q)
                    }
            })
            .collect()
    }
}

impl Viewer {
    pub(super) fn board_task(&mut self, view: View, id: String, link: String) {
        let Some(bar) = &self.bar else { return };
        if self.pages.pending.is_some()
            || !bar.projects.ready
            || !bar.projects.workspaces.iter().any(|ws| ws.id == id && ws.issue == link)
        {
            return;
        }
        let search = std::mem::take(&mut self.pages.search);
        self.show_page(view, Tool::Tasks);
        self.pages.from_board = Some((id.clone(), search));
        self.pages.tasks.workspace = Some(id);
        self.pages.tasks.reveal = Some(link);
    }

    pub(super) fn back_to_board(&mut self, view: View) {
        let Some((id, search)) = self.pages.from_board.take() else { return };
        let board = std::mem::take(&mut self.pages.board);
        self.show_page(view, Tool::Board);
        self.pages.board = board;
        self.pages.selected = Some(id);
        self.pages.search = search;
    }

    pub(super) fn pick_workspace(&mut self, view: View, id: Option<String>) {
        let Some(bar) = &self.bar else { return };
        let p = &mut self.pages;
        if p.pending.as_ref().is_some_and(|r| !matches!(r.job, Job::Tasks)) {
            return;
        }
        p.editing = false;
        p.keyboard = None;
        p.selected = None;
        p.issues.reset();
        p.tasks.cancel_confirmation();
        if let Some(query) = p.tasks.prior_query.take() {
            p.search = query;
            let Some(id) = id else {
                if p.tasks.workspace(bar).is_none() {
                    p.close();
                }
                return;
            };
            if !bar.projects.workspaces.iter().any(|ws| ws.id == id) {
                p.notice = Some("That workspace is no longer available.".into());
                return;
            }
            if p.tasks.workspace.as_ref() == Some(&id) && !p.tasks.repo.is_empty() {
                return;
            }
            // Retire only this read. A late response from the previous
            // repository must never populate actions for the next one.
            p.pending = None;
            p.notice = None;
            p.tasks = Tasks {
                workspace: Some(id),
                ..Tasks::default()
            };
            p.search = TextField::default();
            view.waker().wake();
        } else {
            p.tasks.prior_query = Some(std::mem::take(&mut p.search));
        }
    }

    pub(in super::super) fn refresh_page(&mut self, view: View) {
        let Some(bar) = &self.bar else {
            return;
        };
        if self.pages.active == Some(Tool::Bots) {
            self.refresh_bot(view);
            return;
        }
        let p = &mut self.pages;
        if p.active != Some(Tool::Tasks) || p.pending.is_some() || p.tasks.requested || p.tasks.picking() {
            return;
        }
        if !bar.projects.ready {
            return;
        }
        let workspace = p.tasks.workspace(bar).or_else(|| {
            p.tasks
                .workspace
                .is_none()
                .then(|| p.tasks.terminal.and_then(|id| bar.projects.workspace(id)))
                .flatten()
        });
        let Some(ws) = workspace else {
            if !bar.projects.workspaces.is_empty() {
                self.pick_workspace(view, None);
            }
            return;
        };
        p.tasks.workspace = Some(ws.id.clone());
        p.tasks.requested = true;
        p.send(view, &self.connection, Job::Tasks, &["github", &ws.id]);
    }

    pub(super) fn task_action(&mut self, view: View, n: u32, intent: Intent, double: bool) {
        let Some(bar) = &self.bar else {
            return;
        };
        let p = &mut self.pages;
        let Some(ws) = p.tasks.workspace(bar) else { return };
        let Some(item) = p.tasks.items.iter().find(|i| i.number == n) else {
            return;
        };
        if intent == Intent::Select {
            p.issues.follow = true;
            p.tasks.selected = Some(n);
            p.tasks.confirming = None;
            if double {
                {
                    let url = item.url.clone();
                    self.open(&url);
                };
            }
            return;
        }
        if p.tasks.selected != Some(n) {
            return;
        }
        let link = format!("{}#{n}", p.tasks.repo);
        match intent {
            Intent::New if p.pending.is_none() => {
                let kind = if item.pr { "PR" } else { "Issue" };
                let name = format!("{kind} {n} {}", item.title);
                let task = LinkedTask { link, name, pr: item.pr };
                self.compose_workspace(view, ws.id.clone(), Some(task), false);
            }
            Intent::Browse => {
                let url = item.url.clone();
                self.open(&url);
            }
            Intent::Link | Intent::Unlink if p.pending.is_none() => {
                if (intent == Intent::Unlink) != ws.issue.eq_ignore_ascii_case(&link) {
                    return;
                }
                p.send(
                    view,
                    &self.connection,
                    Job::Update,
                    &["link", &ws.id, if intent == Intent::Unlink { "" } else { &link }],
                );
            }
            Intent::Change if !item.pr && p.pending.is_none() => p.tasks.confirming = Some(n),
            Intent::Cancel => p.tasks.confirming = None,
            Intent::Confirm if p.tasks.confirming == Some(n) && !item.pr && p.pending.is_none() => {
                let state = item.change().target;
                let repo = p.tasks.repo.clone();
                p.tasks.confirming = None;
                p.send(
                    view,
                    &self.connection,
                    Job::Issue,
                    &["github-state", &ws.id, &repo, "issue", &n.to_string(), state, "confirm"],
                );
            }
            _ => {}
        }
    }

    pub(super) fn task_key(&mut self, view: View, key: &native::Key) -> bool {
        let p = &mut self.pages;
        if p.tasks.picking() {
            if key.code == 0x35 {
                if p.search.value.is_empty() {
                    self.pick_workspace(view, None);
                    return true;
                }
                return false;
            }
            if !matches!(key.code, 0x7e | 0x7d | 0x30 | 0x24 | 0x4c) {
                return false;
            }
            let Some(bar) = &self.bar else { return true };
            let work = p.workspaces(bar);
            let index = work.iter().position(|ws| Some(&ws.id) == p.selected.as_ref());
            if let Some((i, open)) = selection(key, index, work.len()) {
                let id = work[i].id.clone();
                if open {
                    self.pick_workspace(view, Some(id));
                } else {
                    p.selected = Some(id);
                    p.issues.follow = true;
                }
            }
            return true;
        }
        if key.code == 0x35 && p.tasks.confirming.take().is_some() {
            return true;
        }
        if !matches!(key.code, 0x7e | 0x7d | 0x30 | 0x24 | 0x4c) {
            return false;
        }
        let Some(bar) = &self.bar else { return true };
        let Some(ws) = p.tasks.workspace(bar) else { return true };
        let mut work = p.tasks.matches(&p.search.value, &p.tasks.links(bar, ws));
        p.issues.reading_order(&mut work, &STATES, |item| &item.state);
        let index = work.iter().position(|it| Some(it.number) == p.tasks.selected);
        let Some((i, open)) = selection(key, index, work.len()) else {
            return true;
        };
        let n = work[i].number;
        self.task_action(view, n, Intent::Select, open);
        true
    }
}

const STATES: [(&str, &str); 4] = [
    ("open", "Open"),
    ("draft", "Drafts"),
    ("closed", "Closed"),
    ("merged", "Merged"),
];

impl Scene {
    fn task_filters(&mut self, pages: &Pages, theme: &Theme, mut area: Rect, count: usize) -> Rect {
        let state = &pages.tasks;
        let scale = self.scale;
        let px = |n: f64| (n * scale).round() as i32;
        if state.items.is_empty() || (area.height < px(170.) && state.status.is_none() && state.filter == Filter::All) {
            return area;
        }
        let c = &theme.chrome;
        let mut chip = |tag: String, r: Rect, label: &str, action: Action, active: bool| {
            let hover = pages.hover.as_ref() == Some(&action);
            self.control(&tag, r, action);
            let mut p = self.paint();
            if active || hover {
                p.fill(r, 5., if active { tint(theme.accent(), 36) } else { c.group });
            }
            p.text(r, label, Style::Message, Align::Center, if active { theme.accent() } else { c.secondary });
        };
        let mut x = area.x;
        let mut y = area.y;
        let compact = area.width < px(340.);
        for (filter, key, label, width) in [
            (Filter::All, "all", "All", 50.),
            (Filter::Issues, "issues", "Issues", 68.),
            (Filter::Pulls, "pulls", if compact { "PRs" } else { "Pull requests" }, 111.),
            (Filter::Linked, "linked", "Linked", 72.),
        ] {
            let width = if compact { area.width / 4 } else { px(width) };
            chip(format!("task-filter {key}"), rect(x, y, width, px(26.)), label, Action::TaskFilter(filter), state.filter == filter);
            x += width;
        }
        // Status already has a column in the board. In the list it is an
        // independent filter over this report and never runs gh again.
        if pages.issues.list || area.width < px(610.) {
            if area.width < px(720.) {
                x = area.x;
                y += px(32.);
            } else {
                x += px(24.);
            }
            let step = ((area.x + area.width - x) / 5).min(px(72.));
            for (i, (id, label)) in std::iter::once(("all", "All states")).chain(STATES).enumerate() {
                let status = (i != 0).then_some(id);
                let label = if step < px(66.) && i == 0 { "All" } else { label };
                chip(format!("task-status {id}"), rect(x, y, step, px(26.)), label, Action::TaskStatus(status), state.status == status);
                x += step;
            }
        }
        if x + px(82.) <= area.x + area.width {
            self.paint().text(
                rect(area.x + area.width - px(78.), y, px(78.), px(26.)),
                &format!("{count} shown"),
                Style::Note, Align::End, c.secondary,
            );
        }
        let end = y + px(36.);
        area.height = (area.y + area.height - end).max(0);
        area.y = end;
        area
    }

    pub(super) fn tasks(&mut self, pages: &Pages, bar: &Bar, theme: &Theme, mut area: Rect, host: &str) {
        let scale = self.scale;
        let px = |n: f64| (n * scale).round() as i32;
        let c = &theme.chrome;
        let state = &pages.tasks;
        if state.picking() {
            let items = pages
                .workspaces(bar)
                .into_iter()
                .map(|ws| {
                    let path = bar.abbreviate(&ws.folder);
                    layout::Card {
                        icon: if ws.git { Icon::Branch } else { Icon::Folder },
                        captions: layout::Captions::Picker(ws, if ws.name == ws.project {
                            path
                        } else {
                            format!("{} · {path}", ws.name)
                        }),
                        detail: if ws.terminals.is_empty() {
                            "Closed".into()
                        } else {
                            "Open".into()
                        },
                        color: c.secondary,
                        lane: &ws.stage,
                        active: pages.selected.as_ref() == Some(&ws.id),
                        action: Action::TaskWorkspace(ws.id.clone()),
                        shortcut: None,
                        tag: format!("task-workspace {}", ws.name.replace(char::is_whitespace, "_")),
                        extra: String::new(),
                    }
                })
                .collect::<Vec<_>>();
            if items.is_empty() {
                self.no_matches(pages, theme, area, "No matching workspaces");
            } else {
                self.cards(pages, theme, area, &STAGES, items);
            }
            return;
        }
        let Some(ws) = state.workspace(bar) else {
            self.paint().text(
                area,
                "Select a GitHub workspace",
                Style::Entry,
                Align::Center,
                c.secondary,
            );
            return;
        };
        let links = state.links(bar, ws);
        let work = state.matches(&pages.search.value, &links);
        area = self.task_filters(pages, theme, area, work.len());
        if work.is_empty() {
            if pages.pending.is_some() {
                self.empty_state(
                    pages, theme, area,
                    (Icon::Tasks, "Loading GitHub tasks…", "Checking issues and pull requests."),
                    None,
                );
            } else if let Some(reason) = &pages.notice {
                self.empty_state(
                    pages, theme, area, (Icon::Problem, "Couldn’t load GitHub tasks", reason),
                    Some(("page retry", "Try again", Action::Retry)),
                );
            } else if !pages.search.value.is_empty() || state.status.is_some() || state.filter != Filter::All {
                self.no_matches(pages, theme, area, "No matching tasks");
            } else {
                self.empty_state(
                    pages, theme, area,
                    (Icon::Tasks, "No issues or pull requests", "Choose another workspace or refresh to check again."),
                    Some(("page retry", "Refresh tasks", Action::Retry)),
                );
            }
            return;
        }
        if let Some(&it) = work.iter().find(|it| Some(it.number) == state.selected) {
            let n = it.number;
            let linked = links.get(&n);
            let here = linked.is_some_and(|target| target.id == ws.id);
            let confirm = state.confirming == Some(n);
            let change = it.change();
            let compact = area.width < px(785.);
            // Keep the issue number before the variable-length text. A valid
            // owner/repo can be 140 characters, with no word break at all.
            let target = if confirm {
                let width = area.width - if compact { 0 } else { px(203.) };
                repository_lines(&state.repo, (f64::from(width) / scale - 6.).max(1.))
            } else {
                Vec::new()
            };
            let wrapped = target.len().saturating_sub(1) as i32 * px(18.);
            let show_title = confirm && area.height >= px(170.) + wrapped;
            let extra = wrapped + if show_title { px(18.) } else { 0 };
            let short = compact && !confirm && area.height < px(170.);
            let h = px(if short { 58. } else if compact { 86. } else { 54. }) + extra;
            area.height = (area.height - h).max(0);
            let top = area.y + area.height;
            self.paint()
                .fill(rect(area.x, top, area.width, px(0.5).max(1)), 0., c.rule);
            let explanation = if confirm && show_title {
                format!("{} #{n} on GitHub?", change.label)
            } else if confirm {
                format!("{} #{n} on GitHub?  ·  {host}", change.label)
            } else if let Some(ws) = linked {
                format!("#{n} · Linked to {}", ws.name)
            } else if !ws.issue.is_empty() {
                format!("#{n} · {} is linked to {}", ws.name, ws.issue)
            } else {
                format!("#{n} · {} · {}", state.repo, ws.name)
            };
            let task = |intent| Action::Task(n, intent);
            let mut buttons = Vec::new();
            if confirm {
                buttons.push(("confirm", change.label, task(Intent::Confirm)));
                buttons.push(("cancel", "Cancel", task(Intent::Cancel)));
            } else {
                if let Some(target) = linked {
                    let title = if target.terminals.is_empty() { "Open" } else { "Resume" };
                    buttons.push(("resume", title, Action::Open(target.id.clone())));
                }
                buttons.push(("new", "New workspace", task(Intent::New)));
                buttons.push(("github", "GitHub ↗", task(Intent::Browse)));
                buttons.push(if here {
                    ("unlink", "Unlink", task(Intent::Unlink))
                } else if !ws.issue.is_empty() {
                    ("link", "Replace link", task(Intent::Link))
                } else {
                    ("link", "Link here", task(Intent::Link))
                });
                if !it.pr {
                    buttons.push(("state", change.label, task(Intent::Change)));
                }
            }
            let gap = px(5.);
            let count = buttons.len() as i32;
            // Give the longer issue action the spare space before growing
            // shorter labels like Resume and GitHub.
            let issue_width = if !confirm && !it.pr {
                (area.width - (count - 1) * (px(60.) + gap))
                    .max((area.width + gap) / count - gap)
                    .min(px(106.))
            } else {
                0
            };
            let limit = if issue_width > 0 {
                (area.width - issue_width) / (count - 1) - gap
            } else {
                (area.width + gap) / count - gap
            };
            let by = top + px(if short { 26. } else if compact { 44. } else { 12. }) + if compact { extra } else { 0 };
            let height = px(if short { 27. } else { 30. });
            let mut right = area.x + area.width;
            for (index, (name, label, a)) in buttons.into_iter().enumerate() {
                let width = if name == "state" {
                    issue_width
                } else {
                    limit.min(px(match name {
                        "new" => 122.,
                        "confirm" => 106.,
                        "link" if !ws.issue.is_empty() => 98.,
                        _ => 82.,
                    }))
                };
                let r = rect(right - width, by, width, height);
                right = r.x - gap;
                let highlight = index == 0;
                let enabled = pages.pending.is_none() || a == task(Intent::Browse);
                if enabled {
                    self.control(&format!("task-action {name}"), r, a.clone());
                }
                let mut p = self.paint();
                p.fill(
                    r,
                    5.,
                    if pages.hover.as_ref() == Some(&a) {
                        c.focus
                    } else if highlight {
                        tint(theme.accent(), 42)
                    } else {
                        c.group
                    },
                );
                p.text(
                    r,
                    match name {
                        "new" if width < px(110.) => "+ New",
                        "state" if width < px(90.) => change.short,
                        "link" if width < px(86.) && !ws.issue.is_empty() => "Replace",
                        "link" if width < px(66.) => "Link",
                        "github" if width < px(70.) => "GitHub",
                        _ => label,
                    },
                    Style::Message,
                    Align::Center,
                    if !enabled {
                        c.secondary
                    } else if highlight {
                        theme.accent()
                    } else {
                        c.label
                    },
                );
            }
            let text = rect(
                area.x,
                top + px(if compact { 3. } else { 6. }),
                if compact { area.width } else { right - area.x - gap },
                px(20.),
            );
            if confirm {
                self.paint().text(text, &explanation, Style::Title, Align::Start, c.label);
                for (i, line) in target.into_iter().enumerate() {
                    self.paint().text(
                        Rect { y: text.y + px(19.) + i as i32 * px(18.), ..text },
                        line, Style::Message, Align::Start, c.label,
                    );
                }
                if show_title {
                    self.paint().text(
                        Rect { y: text.y + px(19.) + extra, ..text },
                        &format!("{host} · {}", it.title), Style::Note, Align::Start, c.secondary,
                    );
                }
            } else if short {
                self.paint().text(text, &explanation, Style::Message, Align::Start, c.label);
            } else {
                self.paint().text(text, &it.title, Style::Title, Align::Start, c.label);
                self.paint().text(
                    Rect { y: text.y + px(19.), ..text },
                    &explanation,
                    Style::Note, Align::Start, c.secondary,
                );
            }
        }
        let items = work.into_iter().map(|it| {
            let linked = links.get(&it.number);
            let label = if !it.pr { "Issue" } else if linked.is_some() { "PR" } else { "Pull request" };
            let mut info = format!("{label} #{}", it.number);
            let by = if let Some(target) = linked {
                if !it.author.is_empty() {
                    info.push_str(&format!(" · @{}", it.author));
                }
                if pages.issues.list || area.width >= px(1040.) {
                    info.push_str(&format!(" · {}", target.name));
                }
                "Linked".into()
            } else if it.author.is_empty() {
                String::new()
            } else {
                format!("@{}", it.author)
            };
            layout::Card {
                icon: if it.pr { Icon::Branch } else { Icon::Tasks },
                captions: layout::Captions::Plain(&it.title, info),
                detail: by,
                color: if linked.is_some() { theme.accent() } else { c.secondary },
                lane: &it.state,
                active: Some(it.number) == state.selected,
                action: Action::Task(it.number, Intent::Select),
                shortcut: pages.pending.is_none().then(|| {
                    let (name, label) = match linked {
                        Some(ws) if ws.terminals.is_empty() => ("resume", "Open"),
                        Some(_) => ("resume", "Resume"),
                        None => ("start", "Start"),
                    };
                    layout::Shortcut {
                        tag: format!("task-{name} {}", it.number),
                        title: label,
                        action: Action::TaskShortcut(it.number, linked.map(|ws| ws.id.clone())),
                    }
                }),
                tag: format!("task {}", it.number),
                extra: String::new(),
            }
        });
        self.cards(pages, theme, area, &STATES, items.collect());
    }
}

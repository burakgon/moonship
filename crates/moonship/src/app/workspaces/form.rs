//! The form of a new workspace: what it is called, the project, where it
//! starts and what opens in it. It keeps its size whatever is chosen.
use super::layout::{Canvas, compact_path, rect, shorten};
use super::*;
use crate::app::{
    glyphs::Style,
    icons::Icon,
    renderer::Align,
    sidebar::Rect,
    text_field::visible,
};

/// The card between its heading and its buttons, and the row of those.
pub(super) struct Area {
    pub body: Rect,
    pub foot: Rect,
    pub narrow: bool,
}

impl Workspaces {
    /// Draws it, and tells where the caret and the name's text are.
    pub(super) fn form(&self, t: &mut Canvas<'_>, bar: &Bar, area: &Area) -> (Option<Rect>, Rect) {
        use Action::{Back, Base, Create, Program, Project, Refresh, Title};
        let c = t.theme.chrome;
        let scale = t.p.scale;
        let px = |n: f64| (n * scale).round() as i32;
        let Area { body, foot, narrow } = *area;
        let row = |y, h| rect(body.x, y, body.width, h);
        let bottom = body.y + body.height;
        let source = self.source.as_ref();
        let sharing = self.sharing();
        let reading = self.pending.is_some();

        // The labels and the help go before a row gets too low to read.
        let count = if source.is_some() { 3 } else { 2 };
        let gap = px(5.);
        let tall = body.height >= px(250.);
        let label = if tall { px(22.) } else { 0 };
        let under = px(if tall { 28. } else if body.height >= px(118.) { 19. } else { 0. });
        let help = if body.height >= px(190.) { px(20.) } else { 0 };
        let high = (body.height - label - under - help - gap * (count - 1)) / (count + 1);
        let high = high.clamp(px(18.), px(42.));
        if label > 0 {
            t.p.text(row(body.y, label), "Workspace name", Style::Heading, Align::Start, c.label);
        }
        let title = row(body.y + label, high.min(px(38.)));
        let (caret, text) = t.entry(title, Title, &self.title, "e.g. Improve checkout");

        let name = slug(&self.title.value);
        let (words, wrong) = match self.name(bar) {
            Err(Issue::Conflict) if sharing || self.listed(bar, &self.title.value.trim().to_lowercase()) => {
                ("This name is already in use here.".into(), true)
            }
            Err(_) if self.title.value.trim().is_empty() => ("Use a few words to name this task.".into(), false),
            Err(issue) => (issue.message().into(), true),
            Ok(_) if sharing => ("Separate terminals, shared files.".into(), false),
            Ok(_) if self.project.is_none() && !reading => (String::new(), false),
            Ok(_) => (format!("New branch  ·  ms/{name}"), false),
        };
        let ink = |wrong| if wrong { c.status[4] } else { c.secondary };
        t.p.text(row(title.y + title.height, under), &words, Style::Message, Align::Start, ink(wrong));

        let mut y = title.y + title.height + under;
        let mut next = || {
            let r = row(y, high);
            y += high + gap;
            r
        };
        if let Some(source) = source {
            t.choice(next(), Project, "Project", &visible(&source.label), Icon::Folder, source.task.is_none());
        }
        let start = self.project.as_ref().map(|p| self.starting_point(p));
        let from = match start {
            _ if sharing && narrow => "This folder".into(),
            _ if sharing => "This folder   ·   shared files".into(),
            Some(Some(b)) if b.name == "HEAD" || !narrow => format!("{}   ·   {}", visible(&b.name), b.short),
            Some(Some(b)) => visible(&b.name),
            Some(None) => "Choose a branch".into(),
            None if reading => "Reading branches…".into(),
            None => "Not available".into(),
        };
        let branches = self.project.as_ref().is_some_and(|p| !p.bases.is_empty());
        t.choice(next(), Base, "Start from", &from, if sharing { Icon::Folder } else { Icon::Branch }, branches);
        let program = self.program_index(bar);
        let (opens, icon) = match program {
            Some(0) => ("Terminal", Icon::Prompt),
            Some(i) => (self.agents(bar)[i - 1].title(), Icon::Agent),
            None => ("Choose a program", Icon::Agent),
        };
        t.choice(next(), Program, "Open with", opens, icon, true);

        // What is wrong with the name is said beside the name.
        let issue = self.problem.filter(|issue| !matches!(issue, Issue::Conflict | Issue::Invalid));
        let issue = issue
            .or_else(|| program.is_none().then_some(Issue::Unavailable))
            .or_else(|| (!sharing && matches!(start, Some(None))).then_some(Issue::Changed));
        let task = source.and_then(|source| source.task.as_ref());
        let older = format!("Without Git, this needs a newer Moonship on {}.", visible(self.connection.name()));
        let words = match (issue, task) {
            (Some(Issue::Old), _) if self.connection.remote() && source.is_some_and(|source| !source.git) => &older,
            (Some(Issue::Changed), _) if matches!(start, Some(None)) => {
                "This branch is no longer available. Choose another."
            }
            (Some(issue), _) => issue.message(),
            _ if self.eager => "Starts as soon as the branches are read.",
            (_, Some(t)) if t.pr && narrow => "Local link only. The PR head won’t be fetched.",
            (_, Some(t)) if t.pr => "Links locally and starts from the selected base without fetching the PR.",
            (_, Some(_)) => "Links to this issue locally. GitHub stays unchanged.",
            _ if source.is_some_and(|source| sharing && source.unborn) => {
                if narrow { "Commit first for a separate branch." } else { "Make the first commit to start a separate branch." }
            }
            _ if source.is_some_and(|source| sharing && !source.git) => "A separate branch needs a Git repository.",
            _ if sharing => "No new branch. Edits land in this folder.",
            _ if narrow => "Local edits stay here.",
            _ => "Starts from committed files. Your local edits stay here.",
        };
        let mut left = rect(body.x, y - gap, body.width, bottom - y + gap);
        let look_again = sharing && source.is_some_and(|source| source.unborn);
        if left.height >= px(17.) {
            let folder = if !sharing {
                let known = self.project.as_ref().filter(|_| !name.is_empty() && issue.is_none() && !wrong);
                known.map(|p| shorten(&format!("{}/{name}", p.destination), p))
            } else {
                Some(visible(&bar.abbreviate(&self.folder)))
            };
            // The line under it is empty until the folder is known.
            let both = left.height >= px(38.);
            let first = Rect { height: if both { left.height / 2 } else { left.height }, ..left };
            let again = look_again.then(|| rect(left.x + left.width - px(30.), first.y, px(30.), first.height));
            let room = again.map_or(first.width, |r| r.x - first.x - px(4.));
            t.p.text(Rect { width: room, ..first }, words, Style::Message, Align::Start, ink(issue.is_some()));
            if let Some(r) = again {
                t.icon(Refresh, r, Icon::Refresh);
            }
            if let Some(folder) = folder.filter(|_| both) {
                left.y += first.height - px(3.);
                left.height -= first.height + px(1.);
                let path = compact_path(&folder, left.width, scale);
                t.p.text(left, &path, Style::Code, Align::Start, c.secondary);
            }
        }

        let cancel = rect(foot.x, foot.y, px(84.).min(foot.width / 2 - px(4.)), foot.height);
        let returns = source.is_none() || self.list.is_some();
        t.button(Back, cancel, if returns { "Back" } else { "Cancel" }, false, true);
        let wide = if self.stuck() { px(106.) } else { px(172.) };
        let wide = wide.min((foot.width - px(106.)).max(foot.width / 2 - px(4.)));
        let main = rect(foot.x + foot.width - wide, foot.y, wide, foot.height);
        if self.stuck() {
            t.button(Refresh, main, "Refresh", true, true);
        } else {
            let label = if foot.width < px(252.) { "Create" } else { "Create workspace" };
            t.button(Create, main, label, true, self.can_start(bar));
        }
        (caret, text)
    }
}

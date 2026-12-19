//! What the pull request's tab shows beyond 0.30's page (0.31, drawing
//! `10d-pulls.html` 1): its labels and reviewers in the head, what its
//! agent is told, Review with its three verdicts, reactions, one's own
//! comments changed or deleted, the timeline's events, its files with
//! the Viewed ticks GitHub keeps, and its commits. Read by `pull-more`.
//!
//! Follows T3 Code (`PullRequestReviewForm.tsx`: Comment, Approve, Request
//! changes, and no verdict on one's own; `PullRequestReactions.tsx`;
//! `PullRequestTimelineTab.tsx`) and Orca (`pull-request-page/files/
//! viewed-toggle.tsx`, the commits with their checks).
use super::*;

#[derive(Clone, Debug, Default)]
pub(super) struct Label {
    pub id: String,
    pub name: String,
    pub color: Rgb,
}

#[derive(Clone, Debug)]
pub(super) struct Reaction {
    pub content: String,
    pub count: u64,
    pub mine: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Mine {
    pub mine: bool,
    pub edit: bool,
    pub delete: bool,
    pub reactions: Vec<Reaction>,
}

#[derive(Clone, Debug)]
pub(super) struct Commit {
    pub oid: String,
    pub title: String,
    pub author: String,
    pub at: u64,
    pub ci: String,
}

#[derive(Clone, Debug)]
pub(super) struct File {
    pub path: String,
    pub added: u64,
    pub removed: u64,
    /// viewed, unviewed, or changed (a push came since it was ticked).
    pub viewed: String,
}

/// An event of the timeline, as one line: when, who, and what.
#[derive(Clone, Debug)]
pub(super) struct Event {
    pub at: u64,
    pub actor: String,
    pub kind: String,
    pub words: String,
}

#[derive(Debug, Default)]
pub(super) struct More {
    /// Why the extras could not be read: the page shows without them.
    pub failed: Option<String>,
    pub id: String,
    pub labels: Vec<Label>,
    pub repo_labels: Vec<Label>,
    pub reactions: Vec<Reaction>,
    pub comments: HashMap<String, Mine>,
    /// The reader's review not sent yet: its id and its line comments.
    pub pending: Option<(String, u64)>,
    pub commits: Vec<Commit>,
    pub files: Vec<File>,
    pub timeline: Vec<Event>,
}

/// The review being written: its words, and which of Comment (0),
/// Approve (1), Request changes (2).
pub(super) struct Review {
    pub editor: Editor,
    pub verdict: u8,
    pub sending: bool,
}

/// GitHub's reactions, by its word, as the eight it has.
pub(super) const REACTIONS: [(&str, &str); 8] = [
    ("THUMBS_UP", "👍"),
    ("THUMBS_DOWN", "👎"),
    ("LAUGH", "😄"),
    ("HOORAY", "🎉"),
    ("CONFUSED", "😕"),
    ("HEART", "❤️"),
    ("ROCKET", "🚀"),
    ("EYES", "👀"),
];

fn face(content: &str) -> &'static str {
    REACTIONS.iter().find(|(word, _)| *word == content).map_or("?", |(_, face)| face)
}

fn color(hex: &str) -> Rgb {
    let byte = |at: usize| hex.get(at..at + 2).and_then(|h| u8::from_str_radix(h, 16).ok()).unwrap_or(0x88);
    [byte(0), byte(2), byte(4)]
}

fn reactions(j: &J) -> Vec<Reaction> {
    j.arr("reactions")
        .iter()
        .filter_map(|r| {
            let content = r.str("content").filter(|c| REACTIONS.iter().any(|(word, _)| word == c))?.to_owned();
            Some(Reaction { content, count: r.num("count").filter(|n| *n >= 0. && *n < 1e9).unwrap_or(0.) as u64, mine: r.flag("mine") })
        })
        .collect()
}

fn labels(list: &[J]) -> Vec<Label> {
    list.iter().filter_map(|l| Some(Label { id: l.str("id").unwrap_or_default().to_owned(), name: visible(l.str("name")?), color: color(l.str("color").unwrap_or_default()) })).take(100).collect()
}

impl More {
    pub(super) fn failed(reason: String) -> Self {
        Self { failed: Some(reason), ..Self::default() }
    }

    pub(super) fn read(body: &str) -> Option<Self> {
        let root = J::parse(body)?;
        if root.num("version") != Some(1.) {
            return None;
        }
        let comments = root
            .arr("comments")
            .iter()
            .filter_map(|c| Some((c.str("id")?.to_owned(), Mine { mine: c.flag("mine"), edit: c.flag("edit"), delete: c.flag("delete"), reactions: reactions(c) })))
            .take(400)
            .collect();
        let pending = root.get("pending").and_then(|p| Some((p.str("id")?.to_owned(), p.num("comments").filter(|n| *n >= 0. && *n < 1e9).unwrap_or(0.) as u64)));
        let commits = root
            .arr("commits")
            .iter()
            .filter_map(|c| {
                Some(Commit {
                    oid: c.str("oid").filter(|o| o.bytes().all(|b| b.is_ascii_hexdigit()) && o.len() >= 7)?.to_owned(),
                    title: visible(c.str("title").unwrap_or_default()),
                    author: visible(c.str("author").unwrap_or_default()),
                    at: c.num("at").filter(|n| *n >= 0. && *n < 1e12).unwrap_or(0.) as u64,
                    ci: c.str("ci").unwrap_or("none").to_owned(),
                })
            })
            .take(100)
            .collect();
        let files = root
            .arr("files")
            .iter()
            .filter_map(|f| {
                let count = |key: &str| f.num(key).filter(|n| *n >= 0. && *n < 1e9).unwrap_or(0.) as u64;
                Some(File { path: visible(f.str("path")?), added: count("added"), removed: count("removed"), viewed: f.str("viewed").unwrap_or("unviewed").to_owned() })
            })
            .take(100)
            .collect();
        let timeline = root
            .arr("timeline")
            .iter()
            .filter_map(|e| {
                let kind = e.str("kind")?.to_owned();
                let actor = visible(e.str("actor").unwrap_or("someone"));
                let label = e.get("label").and_then(|l| l.str("name")).map(visible).unwrap_or_default();
                let words = match kind.as_str() {
                    "commit" => visible(e.str("title").unwrap_or_default()),
                    "labeled" => format!("added {label}"),
                    "unlabeled" => format!("removed {label}"),
                    "review-requested" => format!("asked {} for a review", visible(e.str("who").unwrap_or("someone"))),
                    "force-pushed" => "pushed over the branch".to_owned(),
                    "ready" => "marked it ready for review".to_owned(),
                    "draft" => "made it a draft".to_owned(),
                    "merged" => "merged it".to_owned(),
                    "closed" => "closed it".to_owned(),
                    "reopened" => "reopened it".to_owned(),
                    _ => return None,
                };
                Some(Event { at: e.num("at").filter(|n| *n >= 0. && *n < 1e12).unwrap_or(0.) as u64, actor, kind, words })
            })
            .take(100)
            .collect();
        Some(Self {
            failed: None,
            id: root.str("id").unwrap_or_default().to_owned(),
            labels: labels(root.arr("labels")),
            repo_labels: labels(root.arr("repoLabels")),
            reactions: reactions(&root),
            comments,
            pending,
            commits,
            files,
            timeline,
        })
    }

    /// The events with commits pushed one after another by one person as
    /// one: "dev pushed 2 commits · Keep the pane's size, Draw only…".
    pub(super) fn events(&self) -> Vec<Event> {
        let mut out: Vec<Event> = Vec::new();
        let mut run: Vec<&Event> = Vec::new();
        let flush = |run: &mut Vec<&Event>, out: &mut Vec<Event>| {
            if let Some(first) = run.first() {
                let titles: Vec<&str> = run.iter().map(|e| e.words.as_str()).collect();
                let words = if run.len() == 1 { format!("pushed a commit · {}", titles.join("")) } else { format!("pushed {} commits · {}", run.len(), titles.join(", ")) };
                out.push(Event { at: run.last().map_or(first.at, |e| e.at), actor: first.actor.clone(), kind: "commits".into(), words });
            }
            run.clear();
        };
        for event in &self.timeline {
            if event.kind == "commit" {
                if run.first().is_some_and(|first| first.actor != event.actor) {
                    flush(&mut run, &mut out);
                }
                run.push(event);
            } else {
                flush(&mut run, &mut out);
                out.push(event.clone());
            }
        }
        flush(&mut run, &mut out);
        out
    }
}

impl PullPage {
    /// Reads the tab's extras of the pull request shown.
    pub(super) fn read_more(&mut self, view: View) {
        let Some(number) = self.page.as_ref().map(|page| page.number) else { return };
        if self.reading_more {
            return;
        }
        let number = number.to_string();
        if self.work(view, move |connection, id| {
            Done::More(request(connection, &["pull-more", id, &number]).map_err(|why| if why == crate::projects::UNKNOWN { OLDER.into() } else { why }).and_then(|body| More::read(&body).ok_or_else(|| OLDER.into())))
        }) {
            self.reading_more = true;
        }
    }

    /// Who is handed work, as the buttons name them: "Claude Code", or
    /// "an agent" where the workspace has several or none.
    pub(super) fn agent_name(&self) -> String {
        match self.agent.as_deref() {
            Some(agent) if !agent.starts_with("the ") => agent.to_owned(),
            _ => "an agent".to_owned(),
        }
    }

    /// What its agent is told, in the head's words.
    pub(super) fn tell_words(&self) -> String {
        let level = match self.tell.as_str() {
            "off" => "Off",
            "everything" => "Everything",
            "failures" => "Failures",
            _ => return format!("Tell {}: {}", self.agent_name().replace("an agent", "the agent"), if self.watch { "Failures" } else { "Off" }),
        };
        format!("Tell {}: {level}", self.agent_name().replace("an agent", "the agent"))
    }

    /// The menu of what its agent is told.
    pub(super) fn tell_menu(&self) -> Vec<Option<(String, bool, String)>> {
        let own = |level: &str| self.tell_own && self.tell == level;
        let default = match crate::settings::current().pull_tell {
            "off" => "Off",
            "everything" => "Everything",
            _ => "Failures only",
        };
        vec![
            Some(("Off".into(), own("off"), "tell:off".into())),
            Some(("Failures only: failed checks, changes asked for, comments, conflicts".into(), own("failures"), "tell:failures".into())),
            Some(("Everything: also passed checks, approvals, the merge queue, merged or closed".into(), own("everything"), "tell:everything".into())),
            None,
            Some((format!("As in Settings ({default})"), !self.tell_own, "tell:default".into())),
        ]
    }

    /// The menu of the repository's labels, each ticked where it has it.
    pub(super) fn labels_menu(&self) -> Vec<Option<(String, bool, String)>> {
        let Some(more) = &self.more else { return vec![Some(("Reading the labels…".into(), false, "none".into()))] };
        if more.repo_labels.is_empty() {
            return vec![Some(("This repository has no labels".into(), false, "none".into()))];
        }
        more.repo_labels
            .iter()
            .filter(|l| !l.id.is_empty())
            .map(|l| {
                let on = more.labels.iter().any(|has| has.id == l.id);
                Some((l.name.clone(), on, format!("label:{}:{}", l.id, if on { "off" } else { "on" })))
            })
            .collect()
    }

    /// The menu of reactions for a subject: the description (0) or a
    /// comment (1 + its place).
    pub(super) fn reactions_menu(&self, subject: usize) -> Vec<Option<(String, bool, String)>> {
        let Some(id) = self.subject(subject) else { return Vec::new() };
        let had = self.reactions_of(subject);
        REACTIONS
            .iter()
            .map(|(word, face)| {
                let mine = had.iter().any(|r| r.content == *word && r.mine);
                Some(((*face).to_owned(), mine, format!("react:{id}:{word}:{}", if mine { "off" } else { "on" })))
            })
            .collect()
    }

    /// The id a reaction goes to: the pull request's, or a comment's.
    pub(super) fn subject(&self, subject: usize) -> Option<String> {
        if subject == 0 {
            return self.more.as_ref().map(|m| m.id.clone()).filter(|id| !id.is_empty()).or_else(|| self.page.as_ref().map(|p| p.id.clone()));
        }
        self.whole().get(subject - 1).map(|c| c.id.clone())
    }

    pub(super) fn reactions_of(&self, subject: usize) -> Vec<Reaction> {
        let Some(more) = &self.more else { return Vec::new() };
        if subject == 0 {
            return more.reactions.clone();
        }
        self.whole().get(subject - 1).and_then(|c| more.comments.get(&c.id)).map(|m| m.reactions.clone()).unwrap_or_default()
    }

    /// The comments "on the whole", in the order the conversation shows
    /// them.
    pub(super) fn whole(&self) -> Vec<crate::projects::host::Comment> {
        self.page.as_ref().map(|page| page.comments.iter().filter(|comment| !comment.body.trim().is_empty() || comment.kind != "comment").cloned().collect()).unwrap_or_default()
    }

    /// A row of reactions under a description or a comment, with its "+":
    /// where the next line starts.
    pub(super) fn reaction_row(&self, d: &mut Draw<'_>, subject: usize, x: i32, y: i32, live: bool) -> i32 {
        let c = d.theme.chrome;
        let shown = self.reactions_of(subject);
        if shown.is_empty() && !live {
            return y;
        }
        let mut cx = x;
        for (n, reaction) in shown.iter().enumerate() {
            let words = format!("{} {}", face(&reaction.content), reaction.count);
            let w = d.wide(Style::Note, &words) + d.px(16.);
            let chip = Rect { x: cx, y, width: w, height: d.px(22.) };
            let ink = if reaction.mine { d.theme.accent() } else { c.secondary };
            d.fill(chip, 11., if reaction.mine { tint(d.theme.accent(), 0x22) } else { d.theme.over() });
            d.text(chip, &words, Style::Note, Align::Center, ink);
            if live {
                d.hit(Spot::Reaction(subject, n), chip);
            }
            let _ = writeln!(d.words, "pr reaction-{subject}.{n} {chip} {}{}", reaction.content, if reaction.mine { " mine" } else { "" });
            cx += w + d.px(6.);
        }
        if live {
            let add = Rect { x: cx, y, width: d.px(40.), height: d.px(22.) };
            let lit = d.lit(Spot::AddReaction(subject));
            d.fill(add, 11., if lit { c.hover } else { d.theme.over() });
            d.text(add, "+ 🙂", Style::Note, Align::Center, c.secondary);
            d.hit(Spot::AddReaction(subject), add);
            let _ = writeln!(d.words, "pr react-{subject} {add} Add a reaction");
        }
        y + d.px(30.)
    }

    /// The head's third row: its labels with "+ Label", and its reviewers
    /// with "+ Reviewer". Where the next row starts.
    pub(super) fn people_row(&self, d: &mut Draw<'_>, page: &Page, row: Rect) {
        let c = d.theme.chrome;
        let live = matches!(page.state, "open" | "draft");
        let mut x = row.x;
        let mut said = String::new();
        let labels = self.more.as_ref().map(|m| m.labels.clone()).unwrap_or_default();
        for (n, label) in labels.iter().enumerate() {
            let w = d.wide(Style::Note, &label.name) + d.px(18.) + if live && page.write { d.px(16.) } else { 0 };
            if x + w > row.x + row.width / 2 {
                break;
            }
            let chip = Rect { x, y: row.y + (row.height - d.px(22.)) / 2, width: w, height: d.px(22.) };
            d.fill(chip, 11., tint(label.color, if d.theme.is_dark() { 0x38 } else { 0x30 }));
            let ink = if d.theme.is_dark() { label.color.map(|v| v.saturating_add(0x30)) } else { label.color.map(|v| v / 2) };
            d.text(Rect { x: chip.x + d.px(9.), width: chip.width - d.px(18.), ..chip }, &label.name, Style::Note, Align::Start, ink);
            if live && page.write {
                let close = Rect { x: chip.x + chip.width - d.px(20.), width: d.px(16.), ..chip };
                d.icon(close, Icon::Close, 8., if d.lit(Spot::Unlabel(n)) { c.label } else { ink });
                d.hit(Spot::Unlabel(n), close);
            }
            let _ = write!(said, " {}", label.name);
            x += w + d.px(6.);
        }
        if live && page.write {
            let words = "+ Label";
            let w = d.wide(Style::Note, words) + d.px(18.);
            let r = Rect { x, y: row.y + (row.height - d.px(24.)) / 2, width: w, height: d.px(24.) };
            if d.lit(Spot::AddLabel) {
                d.fill(r, 7., c.hover);
            }
            d.text(r, words, Style::Note, Align::Center, c.secondary);
            d.hit(Spot::AddLabel, r);
            let _ = writeln!(d.words, "pr add-label {r} + Label");
            x += w + d.px(16.);
        }
        let _ = writeln!(d.words, "pr labels {} {}", Rect { width: x - row.x, ..row }, said.trim());
        // Its reviewers, with the state of each.
        let mut x = x.max(row.x + d.px(8.));
        d.text(Rect { x, width: d.wide(Style::Note, "Reviewers") + d.px(2.), ..row }, "Reviewers", Style::Note, Align::Start, c.tertiary);
        x += d.wide(Style::Note, "Reviewers") + d.px(10.);
        let mut who = String::new();
        for (n, reviewer) in page.reviewers.iter().enumerate() {
            let (word, ink) = match reviewer.state {
                "approved" => ("approved", d.theme.status_label("done")),
                "changes" => ("changes", d.theme.status_label("error")),
                "requested" => ("asked", d.theme.status_label("blocked")),
                "dismissed" => ("dismissed", c.tertiary),
                _ => ("commented", c.secondary),
            };
            let text = format!("{} · {word}", reviewer.name);
            let removable = live && page.write && reviewer.state == "requested" && page.people.contains(&reviewer.name);
            let w = d.wide(Style::Note, &text) + d.px(20.) + if removable { d.px(16.) } else { 0 };
            if x + w > row.x + row.width - d.px(110.) {
                break;
            }
            let chip = Rect { x, y: row.y + (row.height - d.px(22.)) / 2, width: w, height: d.px(22.) };
            d.fill(chip, 11., tint(ink, 0x1e));
            d.text(Rect { x: chip.x + d.px(10.), width: w - d.px(20.), ..chip }, &visible(&text), Style::Note, Align::Start, ink);
            if removable {
                let close = Rect { x: chip.x + chip.width - d.px(20.), width: d.px(16.), ..chip };
                d.icon(close, Icon::Close, 8., if d.lit(Spot::Unrequest(n)) { c.label } else { ink });
                d.hit(Spot::Unrequest(n), close);
            }
            let _ = write!(who, " {}:{}", reviewer.name, reviewer.state);
            x += w + d.px(6.);
        }
        if page.reviewers.is_empty() {
            let none = "No one yet";
            d.text(Rect { x, width: d.wide(Style::Note, none) + d.px(2.), ..row }, none, Style::Note, Align::Start, c.tertiary);
            x += d.wide(Style::Note, none) + d.px(10.);
        }
        if live && page.write && !page.people.is_empty() {
            let words = "+ Reviewer";
            let w = d.wide(Style::Note, words) + d.px(18.);
            let r = Rect { x, y: row.y + (row.height - d.px(24.)) / 2, width: w, height: d.px(24.) };
            if d.lit(Spot::Request) {
                d.fill(r, 7., c.hover);
            }
            d.text(r, words, Style::Note, Align::Center, c.secondary);
            d.hit(Spot::Request, r);
            let _ = writeln!(d.words, "pr add-reviewer {r} + Reviewer");
        }
        let _ = writeln!(d.words, "pr reviewers {row}{who}");
    }

    /// The tabs' right end: Review with the count of line comments waiting
    /// in it.
    pub(super) fn review_button(&self, d: &mut Draw<'_>, page: &Page, tabs: Rect, right: i32) {
        if !matches!(page.state, "open" | "draft") {
            return;
        }
        let pending = self.more.as_ref().and_then(|m| m.pending.as_ref()).map_or(0, |(_, n)| *n);
        let words = if pending > 0 { format!("Review {pending}") } else { "Review".to_owned() };
        let more = d.px(28.);
        let w = super::super::look::button_wide(&words, false, d.scale) + more;
        let r = Rect { x: right - w, y: tabs.y + (tabs.height - d.px(BUTTON)) / 2, width: w, height: d.px(BUTTON) };
        let state = super::super::look::State::hover(d.lit(Spot::Review));
        let kind = if self.review.is_some() { super::super::look::Kind::Primary } else { super::super::look::Kind::Plain };
        // The button and its arrow as one control: its card opens under it.
        super::super::look::split(&mut Paint { marks: &mut d.marks, scale: d.scale }, r, more, &words, kind, state, d.theme);
        d.hit(Spot::Review, r);
        let _ = writeln!(d.words, "pr review {r} {words}");
        self.all_commits(d, Rect { x: r.x, ..tabs });
    }

    /// "All commits", left of Review, while Files shows one commit.
    fn all_commits(&self, d: &mut Draw<'_>, before: Rect) {
        if self.tab != Tab::Files || self.files_want.is_none() {
            return;
        }
        let words = "All commits";
        let w = super::super::look::button_wide(words, false, d.scale);
        let r = Rect { x: before.x - d.px(8.) - w, y: before.y + (before.height - d.px(BUTTON)) / 2, width: w, height: d.px(BUTTON) };
        let state = super::super::look::State::hover(d.lit(Spot::AllCommits));
        super::super::look::button(&mut Paint { marks: &mut d.marks, scale: d.scale }, r, words, None, super::super::look::Kind::Plain, state, d.theme);
        d.hit(Spot::AllCommits, r);
        let _ = writeln!(d.words, "pr all-commits {r} {words}");
    }

    /// The card of a review, under Review: its words, the three verdicts,
    /// what goes with it, and Submit review.
    pub(super) fn review_card(&self, d: &mut Draw<'_>, page: &Page, under: Rect, sheet: Rect) -> Option<Rect> {
        let review = self.review.as_ref()?;
        let c = d.theme.chrome;
        let w = d.px(420.).min(sheet.width - d.px(32.));
        let x = (under.x + under.width - w).max(sheet.x + d.px(16.));
        let own = page.author == page.viewer && !page.viewer.is_empty();
        let field_h = review.editor.height(w - d.px(32.), d.scale).clamp(d.px(70.), d.px(180.));
        let h = d.px(16. + 22. + 10.) + field_h + d.px(12.) + d.px(46.) * 3 + d.px(12. + 34. + 16.) + if own { d.px(22.) } else { 0 };
        let card = Rect { x, y: under.y + under.height + d.px(6.), width: w, height: h };
        super::super::look::surface(&mut Paint { marks: &mut d.marks, scale: d.scale }, card, scale::GROUP, d.theme.plane(2), true, d.theme);
        d.hit(Spot::ReviewAway, card);
        let inner = Rect { x: card.x + d.px(16.), y: card.y + d.px(14.), width: card.width - d.px(32.), height: d.px(22.) };
        d.text(inner, &format!("Review #{}", page.number), Style::Tab, Align::Start, c.label);
        let field = Rect { y: inner.y + d.px(32.), height: field_h, ..inner };
        let well = d.field_frame(field);
        let focused = self.focus == Some(Spot::ReviewField);
        let caret = d.editor(&review.editor, well, "What you think of it, in Markdown", focused, card);
        d.hit(Spot::ReviewField, field);
        let _ = writeln!(d.words, "pr review-field {field}{} text {}", if focused { " focus" } else { "" }, visible(&review.editor.field.value.replace('\n', "⏎")));
        let mut y = field.y + field.height + d.px(12.);
        for (n, (name, says)) in [("Comment", "Feedback, no verdict."), ("Approve", "Ready to merge."), ("Request changes", "Must change before merging.")].iter().enumerate() {
            let usable = n == 0 || !own;
            let row = Rect { x: inner.x, y, width: inner.width, height: d.px(42.) };
            if usable && d.lit(Spot::Verdict(n as u8)) {
                d.fill(row, 8., c.hover);
            }
            let chosen = review.verdict == n as u8;
            let dot = Rect { x: row.x + d.px(8.), y: row.y + d.px(13.), width: d.px(16.), height: d.px(16.) };
            d.fill(dot, 8., if chosen { tint(d.theme.accent(), 0xff) } else { tint(c.secondary, 0x40) });
            if chosen {
                d.fill(Rect { x: dot.x + d.px(5.), y: dot.y + d.px(5.), width: d.px(6.), height: d.px(6.) }, 3., tint(d.theme.plane(2), 0xff));
            }
            let ink = if usable { c.label } else { c.tertiary };
            d.text(Rect { x: row.x + d.px(34.), y: row.y + d.px(3.), width: row.width - d.px(40.), height: d.px(20.) }, name, Style::Tab, Align::Start, ink);
            d.text(Rect { x: row.x + d.px(34.), y: row.y + d.px(21.), width: row.width - d.px(40.), height: d.px(18.) }, says, Style::Note, Align::Start, c.tertiary);
            if usable {
                d.hit(Spot::Verdict(n as u8), row);
            }
            let _ = writeln!(d.words, "pr verdict-{n} {row} {name}{}{}", if chosen { " chosen" } else { "" }, if usable { "" } else { " off" });
            y += d.px(46.);
        }
        if own {
            let why = "You can't approve your own pull request.";
            d.text(Rect { x: inner.x + d.px(34.), y, width: inner.width, height: d.px(18.) }, why, Style::Note, Align::Start, c.tertiary);
            y += d.px(22.);
        }
        y += d.px(12.);
        let pending = self.more.as_ref().and_then(|m| m.pending.as_ref()).map_or(0, |(_, n)| *n);
        let goes = match pending {
            0 => String::new(),
            1 => "1 line comment goes too".to_owned(),
            n => format!("{n} line comments go too"),
        };
        let row = Rect { x: inner.x, y, width: inner.width, height: d.px(34.) };
        d.text(row, &goes, Style::Note, Align::Start, c.secondary);
        let words = if review.sending { "Sending…" } else { "Submit review" };
        let bw = super::super::look::button_wide(words, false, d.scale);
        let ready = !review.sending && (review.verdict != 2 || !review.editor.field.value.trim().is_empty()) && (review.verdict != 0 || pending > 0 || !review.editor.field.value.trim().is_empty());
        d.button(Spot::Submit, Rect { x: row.x + row.width - bw, width: bw, ..row }, words, Look::Primary, ready);
        let _ = writeln!(d.words, "pr review-card {card} {goes}");
        focused.then_some(caret)
    }

    /// The Files tab: each file with its lines and its Viewed tick, and how
    /// many are viewed. Where it ends.
    pub(super) fn files_body(&self, d: &mut Draw<'_>, at: Rect, body: Rect) -> i32 {
        let c = d.theme.chrome;
        let mut y = at.y;
        let Some(more) = self.more.as_ref().filter(|m| m.failed.is_none()) else {
            let says = self.more.as_ref().and_then(|m| m.failed.clone()).unwrap_or_else(|| "Reading its files…".into());
            d.text(Rect { y, height: d.px(22.), ..at }, &says, Style::Quiet, Align::Start, c.tertiary);
            let _ = writeln!(d.words, "pr files-says {} {says}", Rect { y, height: d.px(22.), ..at });
            return y + d.px(30.);
        };
        let viewed = more.files.iter().filter(|f| f.viewed == "viewed").count();
        let head = format!("{viewed} of {} viewed", more.files.len());
        d.text(Rect { y, height: d.px(22.), ..at }, &head, Style::Note, Align::Start, c.secondary);
        let note = "Tick a file as viewed: GitHub keeps the tick, and a push to it unticks it.";
        d.text(Rect { x: at.x + d.wide(Style::Note, &head) + d.px(16.), y, width: at.width, height: d.px(22.) }, note, Style::Note, Align::Start, c.tertiary);
        let _ = writeln!(d.words, "pr files-head {} {head}", Rect { y, height: d.px(22.), ..at });
        y += d.px(32.);
        for (n, file) in more.files.iter().enumerate() {
            let row = Rect { y, height: d.px(ROW), ..at };
            if row.y + row.height >= body.y && row.y <= body.y + body.height {
                let (letter, path) = match file.path.rsplit_once('/') {
                    Some((folder, name)) => (name.to_owned(), folder.to_owned()),
                    None => (file.path.clone(), String::new()),
                };
                d.icon(Rect { width: d.px(16.), ..row }, Icon::File, 13., c.secondary);
                let nw = d.wide(Style::Code, &letter);
                d.text(Rect { x: row.x + d.px(24.), width: nw + 2, ..row }, &letter, Style::Code, Align::Start, c.label);
                d.text(Rect { x: row.x + d.px(32.) + nw, width: d.px(260.), ..row }, &path, Style::Note, Align::Start, c.tertiary);
                let counts = format!("+{} −{}", file.added, file.removed);
                let tick_w = d.wide(Style::Note, "Viewed") + d.px(30.);
                let tick = Rect { x: row.x + row.width - tick_w, width: tick_w, ..row };
                let cw = d.wide(Style::Note, &counts);
                d.text(Rect { x: tick.x - cw - d.px(16.), width: cw + 2, ..row }, &counts, Style::Note, Align::Start, c.secondary);
                if file.viewed == "changed" {
                    let words = "Changed since you viewed it";
                    let ww = d.wide(Style::Note, words);
                    d.text(Rect { x: tick.x - cw - ww - d.px(32.), width: ww + 2, ..row }, words, Style::Note, Align::Start, d.theme.status_label("blocked"));
                }
                let on = file.viewed == "viewed";
                let boxed = Rect { x: tick.x + d.px(4.), y: row.y + (row.height - d.px(14.)) / 2, width: d.px(14.), height: d.px(14.) };
                d.fill(boxed, 3., if on { tint(d.theme.accent(), 0xff) } else { tint(c.secondary, 0x30) });
                if on {
                    d.icon(boxed, Icon::Check, 9., d.theme.plane(0));
                }
                d.text(Rect { x: boxed.x + d.px(20.), width: tick.width - d.px(24.), ..row }, "Viewed", Style::Note, Align::Start, c.secondary);
                if d.lit(Spot::Viewed(n)) {
                    d.fill(tick, 6., c.hover);
                }
                d.hit(Spot::Viewed(n), tick);
            }
            let _ = writeln!(d.words, "pr file-{n} {row} {} +{} -{} {}", file.path, file.added, file.removed, file.viewed);
            y += d.px(ROW + 2.);
        }
        y
    }

    /// The Commits tab: each commit, its short hash, who and when, and its
    /// checks. A press offers what can be done with it.
    pub(super) fn commits_body(&self, d: &mut Draw<'_>, at: Rect, body: Rect) -> i32 {
        let c = d.theme.chrome;
        let mut y = at.y;
        let Some(more) = self.more.as_ref().filter(|m| m.failed.is_none()) else {
            let says = self.more.as_ref().and_then(|m| m.failed.clone()).unwrap_or_else(|| "Reading its commits…".into());
            d.text(Rect { y, height: d.px(22.), ..at }, &says, Style::Quiet, Align::Start, c.tertiary);
            return y + d.px(30.);
        };
        let now = now();
        for (n, commit) in more.commits.iter().enumerate().rev() {
            let row = Rect { y, height: d.px(52.), ..at };
            if row.y + row.height >= body.y && row.y <= body.y + body.height {
                if d.lit(Spot::CommitRow(n)) {
                    d.fill(row, 8., c.hover);
                }
                d.icon(Rect { x: row.x + d.px(8.), width: d.px(16.), height: d.px(30.), ..row }, Icon::Commit, 13., c.secondary);
                let short = commit.oid.get(..7).unwrap_or(&commit.oid);
                let sw = d.wide(Style::Code, short);
                d.text(Rect { x: row.x + row.width - sw - d.px(10.), y: row.y + d.px(6.), width: sw + 2, height: d.px(20.) }, short, Style::Code, Align::Start, c.secondary);
                d.text(Rect { x: row.x + d.px(34.), y: row.y + d.px(6.), width: row.width - sw - d.px(60.), height: d.px(20.) }, &commit.title, Style::Quiet, Align::Start, c.label);
                let (ci, ink) = match commit.ci.as_str() {
                    "failing" => ("CI failed", d.theme.status_label("error")),
                    "passing" => ("CI passed", d.theme.status_label("done")),
                    "running" => ("CI running", d.theme.status_label("working")),
                    _ => ("", c.tertiary),
                };
                let who = format!("{} · {}", ago(now, commit.at), commit.author);
                let ww = d.wide(Style::Note, &who);
                d.text(Rect { x: row.x + d.px(34.), y: row.y + d.px(28.), width: ww + 2, height: d.px(18.) }, &who, Style::Note, Align::Start, c.tertiary);
                if !ci.is_empty() {
                    d.text(Rect { x: row.x + d.px(46.) + ww, y: row.y + d.px(28.), width: d.wide(Style::Note, ci) + 2, height: d.px(18.) }, ci, Style::Note, Align::Start, ink);
                }
                d.hit(Spot::CommitRow(n), row);
            }
            let _ = writeln!(d.words, "pr commit-{n} {row} {} {} {}", commit.oid.get(..7).unwrap_or_default(), commit.ci, commit.title);
            y += d.px(56.);
        }
        if more.commits.is_empty() {
            d.text(Rect { y, height: d.px(22.), ..at }, "No commits.", Style::Quiet, Align::Start, c.tertiary);
            y += d.px(30.);
        }
        y
    }

    /// The menu of a commit: Copy Hash, Open on GitHub.
    pub(super) fn commit_menu(&self, n: usize) -> Vec<Option<(String, bool, String)>> {
        let Some(commit) = self.more.as_ref().and_then(|m| m.commits.get(n)) else { return Vec::new() };
        vec![
            Some(("Show its changes".into(), false, format!("commit-show:{}", commit.oid))),
            None,
            Some(("Copy Hash".into(), false, format!("copy-hash:{}", commit.oid))),
            Some(("Open on GitHub".into(), false, format!("commit-site:{}", commit.oid))),
        ]
    }

    /// The menu of one's own comment: Edit, Delete.
    pub(super) fn comment_menu(&self, n: usize) -> Vec<Option<(String, bool, String)>> {
        let comments = self.whole();
        let Some(comment) = comments.get(n) else { return Vec::new() };
        let Some(mine) = self.more.as_ref().and_then(|m| m.comments.get(&comment.id)) else { return Vec::new() };
        let mut items = Vec::new();
        if mine.edit {
            items.push(Some(("Edit".into(), false, format!("comment-edit:{n}"))));
        }
        if mine.delete {
            items.push(Some(("Delete…".into(), false, format!("comment-delete:{n}"))));
        }
        items
    }

    /// Whether one's own comment has a "…" with Edit or Delete.
    pub(super) fn own_comment(&self, id: &str) -> bool {
        self.more.as_ref().and_then(|m| m.comments.get(id)).is_some_and(|mine| mine.mine && (mine.edit || mine.delete))
    }

    /// What the menus of the tab pick, past 0.30's: none where it was none
    /// of them.
    pub(super) fn pick_tab(&mut self, view: View, word: &str) -> Option<Outcome> {
        let page = self.page.clone()?;
        let act = |words: &[&str]| words.iter().map(|word| (*word).to_owned()).collect::<Vec<String>>();
        if let Some(level) = word.strip_prefix("tell:") {
            let level = match level {
                "off" => "off",
                "failures" => "failures",
                "everything" => "everything",
                _ => "default",
            };
            self.set_tell(view, level);
        } else if let Some(rest) = word.strip_prefix("label:") {
            if let Some((id, on)) = rest.rsplit_once(':') {
                self.act(view, Spot::AddLabel, act(&["label", id, on]));
            }
        } else if let Some(rest) = word.strip_prefix("react:") {
            let mut parts = rest.splitn(3, ':');
            if let (Some(id), Some(content), Some(on)) = (parts.next(), parts.next(), parts.next()) {
                self.act(view, Spot::AddReaction(0), act(&["react", id, content, on]));
            }
        } else if let Some(n) = word.strip_prefix("comment-edit:").and_then(|n| n.parse::<usize>().ok()) {
            if let Some(comment) = self.whole().get(n) {
                self.changing = Some((comment.id.clone(), Editor::commit(comment.body.clone())));
                self.focus = Some(Spot::EditField);
            }
        } else if let Some(n) = word.strip_prefix("comment-delete:").and_then(|n| n.parse::<usize>().ok()) {
            self.deleting = self.whole().get(n).map(|c| c.id.clone());
        } else if let Some(oid) = word.strip_prefix("commit-show:") {
            if oid.bytes().all(|b| b.is_ascii_hexdigit()) {
                self.show_commit(view, Some(oid.to_owned()));
            }
        } else if let Some(oid) = word.strip_prefix("copy-hash:") {
            let _ = view.set_pasteboard_text(oid);
            self.says = Some(("Copied its hash.".into(), false));
        } else if let Some(oid) = word.strip_prefix("commit-site:") {
            if oid.bytes().all(|b| b.is_ascii_hexdigit()) && page.url.starts_with("https://") {
                return Some(Outcome::Url(format!("{}/commits/{oid}", page.url)));
            }
        } else if word == "answer" {
            self.ask(view, vec!["review".into()]);
        } else {
            return None;
        }
        view.request_frame();
        Some(Outcome::Stay)
    }

    /// A press on what the tab added: true where it was one of them.
    pub(super) fn press_tab(&mut self, view: View, spot: Spot, scene: &Scene) -> Option<Outcome> {
        let page = self.page.clone()?;
        let under = |spot: Spot| scene.place(spot).unwrap_or_default();
        Some(match spot {
            Spot::AddLabel => Outcome::Menu(under(spot), self.labels_menu()),
            Spot::Unlabel(n) => {
                if let Some(label) = self.more.as_ref().and_then(|m| m.labels.get(n)).cloned() {
                    self.act(view, Spot::AddLabel, vec!["label".into(), label.id, "off".into()]);
                }
                Outcome::Stay
            }
            Spot::Tell => Outcome::Menu(under(spot), self.tell_menu()),
            Spot::Review => {
                if self.review.take().is_none() {
                    self.review = Some(Review { editor: Editor::commit(String::new()), verdict: 0, sending: false });
                    self.focus = Some(Spot::ReviewField);
                } else if self.focus == Some(Spot::ReviewField) {
                    self.focus = None;
                }
                Outcome::Stay
            }
            Spot::Verdict(n) => {
                if let Some(review) = &mut self.review {
                    review.verdict = n.min(2);
                }
                Outcome::Stay
            }
            Spot::Submit => {
                if let Some(review) = &mut self.review {
                    let verdict = ["comment", "approve", "request-changes"].get(usize::from(review.verdict)).copied().unwrap_or("comment");
                    let text = review.editor.field.value.trim_end().to_owned();
                    review.sending = true;
                    self.act(view, Spot::Submit, vec!["review".into(), verdict.into(), text]);
                }
                Outcome::Stay
            }
            Spot::ReviewAway | Spot::ReviewField => Outcome::Stay,
            Spot::Reaction(subject, n) => {
                let reaction = self.reactions_of(subject).get(n).cloned();
                if let (Some(id), Some(reaction)) = (self.subject(subject), reaction) {
                    self.act(view, Spot::AddReaction(subject), vec!["react".into(), id, reaction.content, if reaction.mine { "off" } else { "on" }.into()]);
                }
                Outcome::Stay
            }
            Spot::AddReaction(subject) => Outcome::Menu(under(spot), self.reactions_menu(subject)),
            Spot::CommentMenu(n) => Outcome::Menu(under(spot), self.comment_menu(n)),
            Spot::EditSave => {
                if let Some((id, editor)) = &self.changing {
                    let text = editor.field.value.trim_end().to_owned();
                    if !text.trim().is_empty() {
                        let id = id.clone();
                        self.act(view, Spot::EditSave, vec!["edit-comment".into(), id, text]);
                    }
                }
                Outcome::Stay
            }
            Spot::EditCancel => {
                self.changing = None;
                self.focus = None;
                Outcome::Stay
            }
            Spot::DeleteYes => {
                if let Some(id) = self.deleting.take() {
                    self.act(view, Spot::DeleteYes, vec!["delete-comment".into(), id]);
                }
                Outcome::Stay
            }
            Spot::DeleteNo => {
                self.deleting = None;
                Outcome::Stay
            }
            Spot::Viewed(n) => {
                if let Some(file) = self.more.as_mut().and_then(|m| m.files.get_mut(n)) {
                    // Ticked at once; GitHub's answer reads it again.
                    let on = file.viewed != "viewed";
                    file.viewed = if on { "viewed" } else { "unviewed" }.into();
                    let path = file.path.clone();
                    self.act(view, Spot::Viewed(n), vec!["viewed".into(), path, if on { "on" } else { "off" }.into()]);
                }
                Outcome::Stay
            }
            Spot::CommitRow(n) => Outcome::Menu(under(spot), self.commit_menu(n)),
            Spot::AllCommits => {
                self.show_commit(view, None);
                Outcome::Stay
            }
            Spot::EditField => Outcome::Stay,
            _ => {
                let _ = page;
                return None;
            }
        })
    }
}

/// How long ago, in the page's words.
pub(super) fn age_of(now: u64, at: u64) -> String {
    ago(now, at)
}

fn ago(now: u64, at: u64) -> String {
    if at == 0 {
        return String::new();
    }
    super::super::shipping::age(now, at)
}

/// A computer of before 0.31 has none of the tab's extras.
pub(super) const OLDER: &str = "Update Moonship on that computer to see its files, commits and reactions here.";

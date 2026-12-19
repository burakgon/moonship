//! Review (`/review` with Codex): Codex looks over the changes not yet
//! committed, a branch's against this one, a commit, or what the person
//! asks, as Codex's own `/review` offers; its findings come in the
//! conversation.

use super::super::panel::Do;
use super::sheet::{Kind, Line, Row, Tone};
use super::look;
use crate::app::icons::Icon;
use crate::chat::js::J;

/// How many branches and commits are offered.
const MOST: usize = 12;

pub struct Review {
    told: Option<J>,
}

impl Review {
    pub fn new() -> Review {
        Review { told: None }
    }

    fn ask(target: J) -> Vec<Do> {
        vec![Do::Ask(target.with("do", "review"))]
    }
}

impl Kind for Review {
    fn title(&self) -> String {
        "Review".into()
    }

    fn look(&self) -> Option<J> {
        Some(look("review"))
    }

    fn told(&self) -> bool {
        self.told.is_some()
    }

    fn took(&mut self, answer: &J) {
        if answer.get("git").is_some() {
            self.told = Some(answer.clone());
        }
    }

    fn keys(&self) -> &'static str {
        "↩ reviews it"
    }

    fn lines(&self) -> Vec<Line> {
        let Some(told) = &self.told else { return vec![] };
        let mut lines = vec![];
        if told.flag("git") {
            let changed = told.num("changed").unwrap_or(0.);
            let note = match changed {
                0. => "Nothing is changed now".to_owned(),
                1. => "1 file".to_owned(),
                n => format!("{n:.0} files"),
            };
            lines.push(Line::Row(Row { icon: Some(Icon::Pencil), title: "Changes not committed yet".into(), note, press: (changed > 0.).then(|| "changes".to_owned()), ..Row::default() }));
            let branches = told.arr("branches");
            if !branches.is_empty() {
                lines.push(Line::Heading(match told.str("on") {
                    Some(on) => format!("What {on} changes against a branch"),
                    None => "What this changes against a branch".to_owned(),
                }));
                for branch in branches.iter().filter_map(J::as_str).take(MOST) {
                    lines.push(Line::Row(Row { icon: Some(Icon::Branch), title: branch.to_owned(), code: true, press: Some(format!("branch:{branch}")), ..Row::default() }));
                }
            }
            let commits = told.arr("commits");
            if !commits.is_empty() {
                lines.push(Line::Heading("A commit".into()));
                for commit in commits.iter().take(MOST) {
                    let Some(sha) = commit.str("sha") else { continue };
                    let short: String = sha.chars().take(7).collect();
                    lines.push(Line::Row(Row { icon: Some(Icon::Commit), title: commit.str("title").unwrap_or_default().to_owned(), value: short, press: Some(format!("commit:{sha}")), ..Row::default() }));
                }
            }
        } else {
            lines.push(Line::Say("This folder is not in a Git repository: say what Codex should look at.".into(), Tone::Plain, vec![]));
        }
        lines.push(Line::Heading("What you ask".into()));
        lines.push(Line::Field("What Codex should look at, as: the error handling in src/net".into(), "Review".into()));
        lines
    }

    fn act(&mut self, act: &str, typed: &str) -> Vec<Do> {
        match act.split_once(':') {
            Some(("branch", branch)) => Self::ask(J::obj().with("target", "branch").with("branch", branch)),
            Some(("commit", sha)) => {
                let title = self.told.as_ref().and_then(|t| t.arr("commits").iter().find(|c| c.str("sha") == Some(sha)).and_then(|c| c.str("title")).map(str::to_owned)).unwrap_or_default();
                Self::ask(J::obj().with("target", "commit").with("sha", sha).with("title", title))
            }
            _ if act == "changes" => Self::ask(J::obj().with("target", "changes")),
            _ if act == "field" && !typed.is_empty() => Self::ask(J::obj().with("target", "custom").with("instructions", typed)),
            _ => vec![],
        }
    }

    fn done(&mut self, _request: &J, _answer: &J) -> Option<String> {
        Some("Codex reviews it now: what it finds comes in the conversation.".into())
    }
}

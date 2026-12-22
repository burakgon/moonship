//! What a right press on the page offers: on a line, for the lines chosen;
//! on a file's head or its row in the list, for that file. Nothing in it
//! that the page has no button or key for.
use super::{Action, Changes, Offer, Offered, Outcome, Spot, Staging, visible};
use desktop::window::{View, modifiers};

/// What a row of the menu does, with what it was offered for: the page can
/// be read anew while the menu stands open.
pub(super) enum Pick {
    /// With the lines chosen, which are in sight.
    Chosen(Action),
    /// The file, at a line of it.
    Open(String, usize),
    Stage(Staging),
    /// A pull request's file: whether it is to be ticked as viewed.
    Viewed(String, bool),
    /// Where the file is, to be copied.
    Path(String),
}

/// The rows as they are put together.
#[derive(Default)]
struct Rows {
    offers: Vec<Offered>,
    picks: Vec<Pick>,
    rule: bool,
}

impl Rows {
    fn add(&mut self, title: impl Into<String>, pick: Pick) {
        let rule = std::mem::take(&mut self.rule) && !self.offers.is_empty();
        self.offers.push(Offered { title: title.into(), offer: Offer::Pressed(self.picks.len()), ticked: None, key: None, rule, heading: None, off: false });
        self.picks.push(pick);
    }

    /// The last row's key.
    fn key(&mut self, key: &'static str, held: usize) {
        if let Some(offered) = self.offers.last_mut() {
            offered.key = Some((key, held));
        }
    }
}

/// ⌘, or Control on Linux, as the page's own keys have it.
const PRIMARY: usize = if cfg!(target_os = "linux") { modifiers::CONTROL } else { modifiers::COMMAND };

impl Changes {
    /// For a line: for all that are chosen where it is one of them, else
    /// for it alone, which this chooses.
    pub(super) fn line_menu(&mut self, spot: Spot) -> Outcome {
        let (at, line) = (spot.file as usize, spot.line as usize);
        if self.at != at || self.span().is_none_or(|(first, last)| line < first || last < line) {
            self.focus(at);
            self.select(line, false);
        }
        let (Some(diff), Some((first, last))) = (self.diff.clone(), self.span()) else { return Outcome::Stay };
        let mut rows = Rows::default();
        if !diff.plain(first, last).is_empty() {
            rows.add("Copy", Pick::Chosen(Action::Copy));
            rows.key("c", modifiers::COMMAND);
        }
        rows.rule = true;
        let comments = self.given.as_ref().is_some_and(|given| given.comments);
        // A comment needs a line of the file to be on.
        if !comments || diff.first_numbered().is_some() {
            rows.add(if comments { "Comment…" } else { "Add Note…" }, Pick::Chosen(Action::Comment));
            rows.key("\r", 0);
        }
        rows.add(self.agent.as_ref().map_or_else(|| "Ask an Agent".to_owned(), |name| format!("Ask {name}")), Pick::Chosen(Action::Quote));
        rows.key("\r", PRIMARY);
        rows.rule = true;
        // The change the line is in, as its head has it.
        let head = diff.hunks.iter().rev().find(|&&head| head <= line);
        if let Some(staging) = head.and_then(|&head| self.staging(Action::StageHunk(Spot::of(at, head)))) {
            rows.add(if staging.out { "Unstage Change" } else { "Stage Change" }, Pick::Stage(staging));
        }
        self.about_file(&mut rows, at, line);
        self.offered(at, rows)
    }

    /// For a file. One that is not committed has the menu it has among the
    /// changes in the panel.
    pub(super) fn file_menu(&mut self, at: usize) -> Outcome {
        let Some(section) = self.sections.get(at) else { return Outcome::Stay };
        if self.uncommitted() {
            return Outcome::About(section.file.path.clone(), section.file.status == 'D');
        }
        let mut rows = Rows::default();
        if let Some(viewed) = self.viewed(at) {
            rows.add("Viewed", Pick::Viewed(section.file.path.clone(), !viewed));
            if let Some(offered) = rows.offers.last_mut() {
                offered.ticked = Some(viewed);
            }
            rows.rule = true;
        }
        let line = if at == self.at { self.selected } else { None };
        self.about_file(&mut rows, at, line.unwrap_or_else(|| self.top_line_of(at)));
        self.offered(at, rows)
    }

    /// What both offer for the file: it whole into the commit, it itself,
    /// and where it is.
    fn about_file(&self, rows: &mut Rows, at: usize, line: usize) {
        let Some(section) = self.sections.get(at) else { return };
        let path = &section.file.path;
        if let Some(staging) = self.staging(Action::StageFile(at)) {
            rows.add(if staging.out { "Unstage File" } else { "Stage File" }, Pick::Stage(staging));
        }
        rows.rule = true;
        let here = self.given.is_none() && !self.home.folder.is_empty();
        if here && section.file.status != 'D' {
            rows.add("Open File", Pick::Open(path.clone(), self.line_from(at, line)));
        }
        rows.rule = true;
        rows.add("Copy Relative Path", Pick::Path(path.clone()));
        if here {
            rows.add("Copy Path", Pick::Path(format!("{}/{path}", self.home.folder.trim_end_matches('/'))));
        }
    }

    fn offered(&mut self, at: usize, rows: Rows) -> Outcome {
        let name = self.sections.get(at).map(|section| visible(section.file.path.rsplit('/').next().unwrap_or_default())).unwrap_or_default();
        self.picks = rows.picks;
        Outcome::Offers(name, rows.offers)
    }

    /// Does what was chosen in it.
    pub(super) fn take_pick(&mut self, view: View, at: usize) -> Outcome {
        let mut picks = std::mem::take(&mut self.picks);
        if at >= picks.len() {
            return Outcome::Stay;
        }
        match picks.swap_remove(at) {
            Pick::Chosen(action) if self.selected.is_some() => return self.activate(view, action),
            // The lines went meanwhile.
            Pick::Chosen(_) => {}
            Pick::Open(path, line) => return Outcome::File(path, line),
            Pick::Stage(staging) => return Outcome::Stage(staging),
            Pick::Viewed(path, viewed) => {
                if let Some(at) = self.sections.iter().position(|section| section.file.path == path).filter(|&at| self.viewed(at) == Some(!viewed)) {
                    return self.activate(view, Action::Viewed(at));
                }
            }
            Pick::Path(path) => {
                if view.set_pasteboard_text(&path).is_ok() {
                    self.told(view, "Copied");
                }
            }
        }
        view.request_frame();
        Outcome::Stay
    }
}

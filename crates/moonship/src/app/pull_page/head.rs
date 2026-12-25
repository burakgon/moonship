//! The head of a pull request's tab, on the shared head of pages: its
//! tile, title, number and tag; under them its branch and where it stands,
//! in one line; at its right its one main action and "…", or the question
//! of a press that waits for its second in their place. Under the head a
//! line for each notice, then the row of its tabs with Review at its end.
use super::*;
use crate::app::look::{self, Kind, State};
use crate::app::page::{self, Bit, Button, Head, HeadLaid, Lit, Main, Notice, Part, Question, Tone};

/// A bit of the line under the name, its words owned.
#[derive(Clone, Debug)]
pub(super) struct Said {
    pub words: String,
    pub icon: Option<Icon>,
    pub tone: Tone,
}

impl Said {
    fn plain(words: impl Into<String>) -> Self {
        Said { words: words.into(), icon: None, tone: Tone::Plain }
    }

    /// What the line is about: its words stand out, after its tone's icon;
    /// what failed has its cross in a ring, as a check's row has.
    fn toned(words: impl Into<String>, tone: Tone) -> Self {
        let icon = if matches!(tone, Tone::Bad) { Icon::Failed } else { tone.icon() };
        Said { words: words.into(), icon: Some(icon), tone }
    }
}

/// Where a pull request stands, as its head says it: what the line under
/// its name says after the branch, its one main action and whether its
/// arrow offers more, its plain buttons, and the question of a press that
/// waits for its second.
pub(super) struct Standing {
    pub bits: Vec<Said>,
    pub main: Option<(Spot, String, bool)>,
    pub plain: Vec<(Spot, String)>,
    pub asking: Option<Asking>,
}

/// A press that waits for its second, as the head asks it.
pub(super) struct Asking {
    /// What stands in the line under the name meanwhile: what a close does,
    /// or what changed since the press. Else the line stays as it was.
    pub line: Option<Said>,
    /// Red words in the line's place: what a merge past them goes past.
    pub words: String,
    pub go: Spot,
    pub go_words: String,
    pub danger: bool,
}

/// A bit of the head's line with how it is drawn.
struct Shown {
    said: Said,
    mono: bool,
    tail: bool,
    short: bool,
}

/// The head as it is drawn, its words owned.
pub(super) struct Heading {
    tile: (Icon, Rgb),
    name: String,
    number: String,
    tag: Option<(&'static str, Rgb)>,
    /// The branch and its base where the line says them: a narrow head
    /// shortens the branch and keeps "into main".
    branch: Option<(String, String)>,
    bits: Vec<Shown>,
    /// Its spot, words, arrow, whether it is off, and its arrow's tip.
    main: Option<(Spot, String, bool, bool, &'static str)>,
    plain: Vec<(Spot, String, bool)>,
    /// Red words or none, the answer's spot, its words, and whether it is
    /// red.
    question: Option<(String, Spot, String, bool)>,
}

impl Heading {
    /// The shared head of it, for as long as `f` runs.
    fn with<R>(&self, f: impl FnOnce(&Head<'_>) -> R) -> R {
        let bits: Vec<Bit<'_>> = self.bits.iter().map(|b| Bit { words: &b.said.words, icon: b.said.icon, tone: b.said.tone, mono: b.mono, tail: b.tail, short: b.short }).collect();
        let plain: Vec<Button<'_>> = self.plain.iter().map(|(_, words, off)| Button { words, off: *off, ..Button::default() }).collect();
        let main = self.main.as_ref().map(|(_, words, arrow, off, tip)| Main { words, arrow: *arrow, arrow_tip: tip, off: *off, ..Main::default() });
        let question = self.question.as_ref().map(|(words, _, go, danger)| Question { words, cancel: "Cancel", go, danger: *danger });
        let head = Head {
            tile: Some(self.tile),
            name: &self.name,
            number: (!self.number.is_empty()).then_some(self.number.as_str()),
            tag: self.tag,
            state: &bits,
            second: true,
            plain: &plain,
            main,
            more: true,
            question,
            stress: true,
            under: true,
            ..Head::default()
        };
        f(&head)
    }

    /// Lays it out in `r`. Where the branch had to be shortened, it is cut
    /// at its end and keeps what it goes into: "ms/skip-i… into main"; one
    /// of which no name would be left goes, for how the pull request stands.
    fn lay(&mut self, r: Rect, scale: f64) -> HeadLaid {
        let mut laid = self.with(|h| page::head_at(r, h, scale));
        // What is asked for without who is asked, where there is no room for
        // both: "Fix the Checks". Its tip says the rest.
        let room = laid.spots.rect(Part::Main).map_or(0, |main| main.width);
        if let Some((_, words, ..)) = &mut self.main
            && look::button_wide(words, false, scale) > room
            && let Some(what) = words.strip_prefix("Ask ").and_then(|asked| asked.split_once(" to ")).map(|(_, what)| what.to_owned())
        {
            *words = what;
            laid = self.with(|h| page::head_at(r, h, scale));
        }
        let Some((branch, base)) = self.branch.clone() else { return laid };
        let (Some(at), Some(shown)) = (laid.spots.rect(Part::Bit(0)), laid.shown(Part::Bit(0))) else { return laid };
        if self.bits.first().is_none_or(|first| first.said.words == shown) {
            return laid;
        }
        let into = format!(" into {base}");
        let icon = (19. * scale).round() as i32;
        let room = f64::from((at.width - icon).max(0)) / scale - Style::Mono.wide(&into);
        let short = cut_end(Style::Mono, &branch, room.max(0.));
        if self.bits.len() > 1 && short.chars().count() < 5 {
            self.bits.remove(0);
            self.branch = None;
        } else if let Some(first) = self.bits.first_mut() {
            first.said.words = format!("{short}{into}");
            first.short = false;
        }
        self.with(|h| page::head_at(r, h, scale))
    }

    /// The part of the head a spot is.
    fn part_of(&self, spot: Spot) -> Option<Part> {
        match spot {
            Spot::More => Some(Part::More),
            Spot::Methods => Some(Part::MainArrow),
            Spot::Disarm if self.question.is_some() => Some(Part::Cancel),
            _ if self.question.as_ref().is_some_and(|(_, go, ..)| *go == spot) => Some(Part::Go),
            _ if self.main.as_ref().is_some_and(|(main, ..)| *main == spot) => Some(Part::Main),
            _ => self.plain.iter().position(|(plain, ..)| *plain == spot).map(Part::Plain),
        }
    }
}

/// The name a press of the head goes by in the seams.
fn seam(spot: Spot) -> &'static str {
    match spot {
        Spot::Merge => "merge",
        Spot::Auto => "auto",
        Spot::AutoOff => "auto-off",
        Spot::Ready => "ready",
        Spot::Shut => "shut",
        Spot::Reopen => "reopen",
        Spot::Dequeue => "unqueue",
        Spot::DeleteBranch => "delete-branch",
        Spot::Enqueue => "queue",
        Spot::Update => "update",
        Spot::Fix => "fix-main",
        Spot::Answer => "answer-main",
        Spot::Conflicts => "conflicts-main",
        _ => "button",
    }
}

/// The tabs in their order, each with its seam's word.
const TABS: [(Tab, &str, &str); 4] = [(Tab::Conversation, "Conversation", "conversation"), (Tab::Checks, "Checks", "checks"), (Tab::Files, "Files", "files"), (Tab::Commits, "Commits", "commits")];

/// A tab's word in the seams and in the menu of the tabs with no room.
pub(super) fn tab_word(tab: Tab) -> &'static str {
    TABS.iter().find(|(t, ..)| *t == tab).map_or("", |(_, _, word)| word)
}

impl PullPage {
    /// Who is handed work, in a button's title: "Claude Code", or "an
    /// Agent" where the workspace has several or none.
    pub(super) fn agent_title(&self) -> String {
        match self.agent.as_deref() {
            Some(agent) if !agent.starts_with("the ") => agent.to_owned(),
            _ => "an Agent".to_owned(),
        }
    }

    /// Where it stands: what the head says of it, and what can be done.
    pub(super) fn standing(&self, page: &Page) -> Standing {
        let counted: Vec<_> = page.checks.iter().filter(|check| !matches!(check.state, "skipped" | "neutral" | "cancelled")).collect();
        let failing = counted.iter().filter(|check| check.failed()).count();
        let done = counted.iter().filter(|check| matches!(check.state, "passing" | "failing")).count();
        let checks = match (counted.len(), failing) {
            (0, _) => "No checks ran".to_owned(),
            (1, 0) if done == 1 => "Its one check passed".to_owned(),
            (all, 0) if done == all => format!("All {all} checks passed"),
            (all, 0) => format!("{done} of {all} checks finished"),
            (all, failed) => format!("{failed} of {all} checks failed"),
        };
        let who = |state: &str| page.reviewers.iter().filter(|r| r.state == state).map(|r| r.name.as_str()).collect::<Vec<_>>().join(", ");
        let (changes, waiting, approved) = (who("changes"), who("requested"), who("approved"));
        let changes = if changes.is_empty() { "Changes asked for".to_owned() } else { format!("Changes asked for by {changes}") };
        let waiting = if waiting.is_empty() { "Waiting for a review".to_owned() } else { format!("Waiting for a review from {waiting}") };
        let live = matches!(page.state, "open" | "draft");
        let running = page.checks_state() == "running";
        let method = self.method.unwrap_or(Method::Merge);
        let mut standing = Standing { bits: Vec::new(), main: None, plain: Vec::new(), asking: None };
        let mut second = String::new();
        match page.state {
            "merged" => {
                standing.bits.push(Said::plain(format!("Merged into {}", page.base)));
                second.clone_from(&checks);
            }
            "closed" => {
                standing.bits.push(Said::plain("Closed without being merged"));
                if page.write {
                    standing.plain.push((Spot::Reopen, "Reopen".into()));
                }
            }
            "draft" => {
                standing.bits.push(Said::plain("A draft: not ready for a review yet"));
                second.clone_from(&checks);
                if page.write {
                    standing.main = Some((Spot::Ready, "Mark Ready for Review".into(), false));
                }
            }
            _ => {
                let approval = page.checks.iter().any(|check| check.state == "approval");
                let first = if page.queue > 0 {
                    Said::toned(format!("In the merge queue, place {}", page.queue), Tone::Busy)
                } else if let Some(auto) = page.auto {
                    Said::toned(format!("Merges itself once its checks pass ({})", auto.word()), Tone::Busy)
                } else if page.mergeable == "no" {
                    Said::toned(format!("Conflicts with {}", page.base), Tone::Bad)
                } else if failing > 0 {
                    Said::toned(checks.clone(), Tone::Bad)
                } else if running {
                    Said::toned("Checks are running", Tone::Busy)
                } else if approval {
                    Said::toned("Its workflows wait for a maintainer to approve them on GitHub", Tone::Warn)
                } else if page.behind {
                    Said::toned(format!("Behind {}, which has commits this branch lacks", page.base), Tone::Warn)
                } else if page.review == "changes" {
                    Said::toned(changes.clone(), Tone::Warn)
                } else if page.review == "required" {
                    Said { icon: Some(Icon::Eye), ..Said::toned(waiting.clone(), Tone::Warn) }
                } else if approved.is_empty() {
                    Said::toned("Ready to merge", Tone::Good)
                } else {
                    standing.bits.push(Said::toned(format!("Approved by {approved}"), Tone::Good));
                    Said::plain("Ready to merge")
                };
                standing.bits.push(first);
                // The next thing that stands in the way, after the first:
                // none beside conflicts, which an agent is asked to resolve.
                // Beside failed or running checks the review is said, as
                // the checks are; beside a branch behind, only a review
                // that still holds it, and else its checks.
                let review = match page.review {
                    "changes" => changes,
                    "required" => waiting,
                    "approved" if !approved.is_empty() => format!("Approved by {approved}"),
                    _ => String::new(),
                };
                second = if page.mergeable == "no" {
                    String::new()
                } else if page.queue > 0 || page.auto.is_some() {
                    if running { "Checks are running".to_owned() } else { checks.clone() }
                } else if failing > 0 || running || page.behind && matches!(page.review, "changes" | "required") {
                    review
                } else {
                    checks.clone()
                };
                if page.write {
                    let agent = self.agent_title();
                    let behind = page.behind && page.can_update;
                    let armed = self.armed.as_ref().map(|armed| armed.spot);
                    if page.queue > 0 {
                        standing.plain.push((Spot::Dequeue, "Remove from Queue".into()));
                    } else if page.auto.is_some() {
                        standing.plain.push((Spot::AutoOff, "Cancel Auto-Merge".into()));
                    } else if page.mergeable == "no" {
                        standing.main = Some((Spot::Conflicts, format!("Ask {agent} to Resolve the Conflicts"), false));
                    } else if running && page.auto_allowed && armed != Some(Spot::Merge) {
                        standing.main = Some((Spot::Auto, "Merge When Checks Pass".into(), false));
                        if behind {
                            standing.plain.push((Spot::Update, "Update Branch".into()));
                        }
                    } else if behind {
                        standing.main = Some((Spot::Update, "Update Branch".into(), false));
                    } else if page.queue_required {
                        standing.main = Some((Spot::Enqueue, "Add to Merge Queue".into(), false));
                    } else if self.holds(page).is_some() {
                        // What holds it is asked of an agent first; a merge
                        // past it is in the arrow's menu.
                        let arrow = self.anyway().is_some() || self.answer_item().is_some();
                        standing.main = Some(if failing > 0 { (Spot::Fix, format!("Ask {agent} to Fix the Checks"), arrow) } else { (Spot::Answer, format!("Ask {agent} to Answer the Review"), arrow) });
                    } else {
                        standing.main = Some((Spot::Merge, method_words(method).to_owned(), page.methods.len() > 1));
                    }
                }
            }
        }
        if second.is_empty() && !page.blocked.is_empty() && live && page.mergeable != "no" {
            second = page.blocked.trim_end_matches('.').to_owned();
        }
        if !page.write && live {
            second = "Only people who may write to this repository merge it".into();
        }
        if !second.is_empty() {
            standing.bits.push(Said::plain(second));
        }
        // Its branch, once it served, is deleted as on GitHub.
        if matches!(page.state, "merged" | "closed") && !page.branch_ref.is_empty() {
            standing.plain.push((Spot::DeleteBranch, "Delete Branch".into()));
        }
        // A press that waits for its second asks in the head. A close from
        // the menu, and a merge past what holds it, say what they do; one
        // whose ground moved says so where the line stood.
        let stale = self.armed.as_ref().and_then(|armed| armed.stale.clone()).map(|stale| Said::toned(stale, Tone::Warn));
        let anyway = self.armed.as_ref().is_some_and(|armed| armed.anyway && armed.spot == Spot::Merge);
        match self.armed.as_ref().map(|armed| armed.spot) {
            Some(Spot::Shut) => {
                let line = Said::plain(format!("This closes #{} on {} without merging it. It can be reopened.", page.number, page.host));
                standing.asking = Some(Asking { line: Some(line), words: String::new(), go: Spot::Shut, go_words: "Close Pull Request".into(), danger: true });
            }
            Some(Spot::Merge) if anyway => {
                let words = match (&stale, self.holds(page)) {
                    (None, Some(holds)) => {
                        let mut holds = holds;
                        if let Some(first) = holds.get(..1) {
                            holds = first.to_uppercase() + holds.get(1..).unwrap_or_default();
                        }
                        format!("{holds}. Merge anyway?")
                    }
                    _ => String::new(),
                };
                standing.asking = Some(Asking { line: stale, words, go: Spot::Merge, go_words: format!("{} Anyway", method_words(method)), danger: true });
            }
            Some(Spot::Merge) if standing.main.as_ref().is_some_and(|(spot, ..)| *spot == Spot::Merge) => {
                standing.asking = Some(Asking { line: stale, words: String::new(), go: Spot::Merge, go_words: method_words(method).to_owned(), danger: false });
            }
            _ => {}
        }
        standing
    }

    /// The head as it is drawn now: spinners turned to `step`.
    fn heading(&self, theme: &Theme, step: u8) -> Heading {
        let state = self.page.as_ref().map_or("open", |page| page.state);
        let ink = state_ink(state, theme);
        let tag = self.page.as_ref().map(|page| {
            let word = match page.state {
                "draft" => "Draft",
                "merged" => "Merged",
                "closed" => "Closed",
                _ => "Open",
            };
            (word, ink)
        });
        // Where there is no pull request, the page says what it is.
        let name = self.page.as_ref().map_or_else(|| "Pull Request".to_owned(), |page| visible(&page.title));
        let number = if self.number == 0 { String::new() } else { self.called() };
        // One that was merged shows its branch come in.
        let icon = if state == "merged" { Icon::Merged } else { Icon::PullRequest };
        let mut heading = Heading { tile: (icon, ink), name, number, tag, branch: None, bits: Vec::new(), main: None, plain: Vec::new(), question: None };
        let Some(page) = &self.page else { return heading };
        let standing = self.standing(page);
        let turned = |said: Said| Said { icon: said.icon.map(|icon| if matches!(icon, Icon::Spinner(_)) { Icon::Spinner(step) } else { icon }), ..said };
        let shown = |said: Said| Shown { said: turned(said), mono: false, tail: false, short: false };
        match standing.asking.as_ref().and_then(|asking| asking.line.clone()) {
            Some(line) => heading.bits.push(shown(line)),
            None => {
                heading.branch = Some((page.branch.clone(), page.base.clone()));
                let branch = Said { words: format!("{} into {}", page.branch, page.base), icon: Some(Icon::Branch), tone: Tone::Plain };
                heading.bits.push(Shown { said: branch, mono: true, tail: false, short: true });
                heading.bits.extend(standing.bits.into_iter().map(shown));
                // Who opened it and when it changed: the tail, which goes
                // first where the head narrows.
                let mut tail = Vec::new();
                if !page.author.is_empty() {
                    tail.push(format!("by {}", page.author));
                }
                if page.updated > 0 {
                    tail.push(format!("updated {}", ago(now(), page.updated)));
                }
                if !tail.is_empty() {
                    heading.bits.push(Shown { said: Said::plain(tail.join(" · ")), mono: false, tail: true, short: false });
                }
            }
        }
        match standing.asking {
            Some(asking) => heading.question = Some((asking.words, asking.go, asking.go_words, asking.danger)),
            None => {
                let asks = |spot: Spot| matches!(spot, Spot::Fix | Spot::Answer | Spot::Conflicts);
                heading.main = standing.main.map(|(spot, words, arrow)| {
                    let (words, off) = if self.acting.contains(&spot) {
                        ("Working…".to_owned(), true)
                    } else if asks(spot) && self.asking {
                        ("Asking…".to_owned(), true)
                    } else {
                        (words, self.busy(spot))
                    };
                    (spot, words, arrow && !off, off, if spot == Spot::Merge { "Merge Method" } else { "Other Ways" })
                });
                heading.plain = standing.plain.into_iter().map(|(spot, words)| (spot, if self.acting.contains(&spot) { "Working…".to_owned() } else { words }, self.busy(spot))).collect();
            }
        }
        heading
    }

    /// Draws the head in `r`, and says each of its parts: gives back where
    /// they lie.
    pub(super) fn draw_head(&self, d: &mut Draw<'_>, r: Rect, step: u8) -> HeadLaid {
        let mut heading = self.heading(d.theme, step);
        let laid = heading.lay(r, d.scale);
        let part_of = |spot: Option<Spot>| spot.and_then(|spot| heading.part_of(spot));
        let lit = Lit { hover: part_of(self.hover), pressed: part_of(self.held), keys: None };
        let mut said = Vec::new();
        heading.with(|h| page::head(&mut Paint { marks: &mut d.marks, scale: d.scale }, &laid, h, lit, d.theme, &mut |part, at, words| said.push((part, at, words.to_owned()))));
        // What had no room is under "…".
        *self.folded.borrow_mut() = laid.folded.iter().filter_map(|part| if let Part::Plain(i) = part { heading.plain.get(*i).map(|(spot, words, _)| (*spot, words.clone())) } else { None }).collect();
        let mut line: Option<Rect> = None;
        for (part, at, words) in said {
            match part {
                Part::Name => {
                    let _ = writeln!(d.words, "pr title {at} {} {}", heading.number, heading.name);
                }
                Part::Tag => {
                    let _ = writeln!(d.words, "pr tag {at} {words}");
                }
                Part::Bit(_) | Part::Words => line = Some(line.map_or(at, |line| Rect { width: at.x + at.width - line.x, ..line })),
                Part::Main => {
                    let Some((spot, words, _, off, _)) = &heading.main else { continue };
                    if !off {
                        d.hit(*spot, at);
                    }
                    let _ = writeln!(d.words, "pr {} {at} {words}{}", seam(*spot), if *off { " off" } else { "" });
                }
                Part::MainArrow => {
                    d.hit(Spot::Methods, at);
                    let _ = writeln!(d.words, "pr methods {at} {}", self.method.map_or("", Method::word));
                }
                Part::Plain(i) => {
                    let Some((spot, words, off)) = heading.plain.get(i) else { continue };
                    if !off {
                        d.hit(*spot, at);
                    }
                    let _ = writeln!(d.words, "pr {} {at} {words}{}", seam(*spot), if *off { " off" } else { "" });
                }
                Part::More => {
                    d.hit(Spot::More, at);
                    let _ = writeln!(d.words, "pr more {at}");
                }
                Part::Cancel => {
                    d.hit(Spot::Disarm, at);
                    let _ = writeln!(d.words, "pr cancel {at} Cancel");
                }
                Part::Go => {
                    let Some((_, go, words, _)) = &heading.question else { continue };
                    d.hit(*go, at);
                    let _ = writeln!(d.words, "pr {} {at} {words}", if *go == Spot::Shut { "shut" } else { seam(*go) });
                }
                _ => {}
            }
        }
        // The line under the name, said whole.
        let Some(page) = &self.page else { return laid };
        let line = line.unwrap_or(Rect { y: r.y + r.height / 2, height: 0, ..r });
        match heading.question.as_ref().filter(|(words, ..)| !words.is_empty()) {
            Some((words, ..)) => {
                let _ = writeln!(d.words, "pr question {line} {words}");
            }
            None => {
                // Where it stands: after its branch, before who opened it.
                let words: Vec<&str> = heading.bits.iter().skip(usize::from(heading.branch.is_some())).filter(|bit| !bit.tail).map(|bit| bit.said.words.as_str()).collect();
                let _ = writeln!(d.words, "pr standing {line} {}", words.join(" · "));
            }
        }
        let _ = writeln!(d.words, "pr state {line} {} {} into {} +{} -{} {} checks {}", page.state, page.branch, page.base, page.added, page.removed, page.files, page.checks_state());
        laid
    }

    /// A line for each notice, under the head; a line under the last.
    pub(super) fn draw_notices(&self, d: &mut Draw<'_>, rects: &[Rect]) {
        for ((words, spot), r) in self.notice_lines().into_iter().zip(rects) {
            let label = match spot {
                Spot::Untold if self.asking => "Asking…".to_owned(),
                Spot::Untold => format!("Hand to {}", self.agent_title()),
                Spot::Beside => match self.beside.as_slice() {
                    [one] => format!("Open {}", one.called()),
                    _ => "Open One…".to_owned(),
                },
                _ if self.outside == 1 => "Read It".to_owned(),
                _ => "Read Them".to_owned(),
            };
            let icon = match spot {
                Spot::Untold => Icon::Eye,
                Spot::Beside => Icon::PullRequest,
                _ => Icon::Warn,
            };
            let buttons = [label.as_str()];
            let notice = Notice { tone: Tone::Plain, icon: Some(icon), words: &words, buttons: &buttons, boxed: false };
            let laid = page::notice_at(*r, &notice, d.scale);
            let usable = spot != Spot::Untold || !self.asking;
            let lit = Lit { hover: (usable && self.hover == Some(spot)).then_some(Part::NoticeButton(0)), pressed: (self.held == Some(spot)).then_some(Part::NoticeButton(0)), keys: None };
            page::notice(&mut Paint { marks: &mut d.marks, scale: d.scale }, &laid, &notice, lit, d.theme, &mut page::quiet);
            let name = match spot {
                Spot::Untold => "untold",
                Spot::Beside => "beside",
                _ => "outside",
            };
            let _ = writeln!(d.words, "pr {name} {r} {words}");
            if let Some(button) = laid.spots.rect(Part::NoticeButton(0)) {
                if usable {
                    d.hit(spot, button);
                }
                let _ = writeln!(d.words, "pr {name}-button {button} {label}{}", if usable { "" } else { " off" });
            }
        }
        if let Some(last) = rects.last() {
            let line = d.px(1.).max(1);
            d.fill(Rect { y: last.y + last.height - line, height: line, ..*last }, 0., d.theme.edge());
        }
    }

    /// The tabs, each with its count, and the count of each.
    fn tab_counts(&self, page: &Page) -> [Option<u32>; 4] {
        let count = |n: usize| (n > 0).then(|| u32::try_from(n).unwrap_or(u32::MAX));
        let open = page.open_threads().count() + page.comments.len();
        // The Checks tab counts the failed ones alone, in red; none where
        // none failed.
        let failed = page.checks.iter().filter(|check| check.failed()).count();
        let commits = self.more.as_ref().map_or(0, |more| more.commits.len());
        [count(open), count(failed), count(page.files as usize), count(commits)]
    }

    /// The row under the head: its tabs at the left, and at the right
    /// Review, with "All Commits" before it while Files shows one commit.
    pub(super) fn draw_row(&self, d: &mut Draw<'_>, page: &Page, r: Rect) {
        let counts = self.tab_counts(page);
        let failed = page.checks.iter().any(|check| check.failed());
        let shown: Vec<page::Tab<'_>> = TABS.iter().zip(counts).map(|((tab, words, _), count)| page::Tab { words, count, bad: *tab == Tab::Checks && failed }).collect();
        let chosen = TABS.iter().position(|(tab, ..)| *tab == self.tab);
        let (review, all) = self.row_end_wide(page, d.scale);
        let slot = review + if all > 0 { all + d.px(page::GAP) } else { 0 };
        let row = page::Row { tabs: &shown, chosen, slot: f64::from(slot) / d.scale, ..page::Row::default() };
        let laid = page::row_at(r, &row, d.scale);
        let part_of = |spot: Option<Spot>| match spot? {
            Spot::Tab(tab) => TABS.iter().position(|(t, ..)| *t == tab).map(Part::Tab),
            Spot::MoreTabs => Some(Part::MoreTabs),
            _ => None,
        };
        let lit = Lit { hover: part_of(self.hover), pressed: part_of(self.held), keys: None };
        page::row(&mut Paint { marks: &mut d.marks, scale: d.scale }, &laid, &row, lit, d.theme, &mut page::quiet);
        for &(part, at) in &laid.spots.parts {
            match part {
                Part::Tab(i) => {
                    let Some((tab, _, word)) = TABS.get(i) else { continue };
                    d.hit(Spot::Tab(*tab), at);
                    let n = counts[i].map_or_else(String::new, |n| n.to_string());
                    let _ = writeln!(d.words, "pr tab-{word} {at}{} {n}", if *tab == self.tab { " chosen" } else { "" });
                }
                Part::MoreTabs => {
                    d.hit(Spot::MoreTabs, at);
                    let _ = writeln!(d.words, "pr more-tabs {at}");
                }
                Part::Slot(_) => self.row_end(d, page, at),
                _ => {}
            }
        }
    }

    /// How wide Review and "All Commits" are, where they show.
    fn row_end_wide(&self, page: &Page, scale: f64) -> (i32, i32) {
        let review = if matches!(page.state, "open" | "draft") { look::select_counted_wide("Review", self.pending(), scale) } else { 0 };
        let all = if self.tab == Tab::Files && self.files_want.is_some() { look::button_wide("All Commits", false, scale) } else { 0 };
        (review, all)
    }

    /// The line comments waiting in one's review.
    pub(super) fn pending(&self) -> usize {
        self.more.as_ref().and_then(|more| more.pending.as_ref()).map_or(0, |(_, n)| usize::try_from(*n).unwrap_or(usize::MAX))
    }

    /// Review, with the line comments waiting in it; its card opens under
    /// it. "All Commits" before it while Files shows one commit.
    fn row_end(&self, d: &mut Draw<'_>, page: &Page, at: Rect) {
        let (review, all) = self.row_end_wide(page, d.scale);
        let mut right = at.x + at.width;
        if review > 0 {
            let pending = self.pending();
            let r = Rect { x: right - review, width: review, ..at };
            let state = State { pressed: self.review.as_ref().is_some_and(|review| review.open) || self.held == Some(Spot::Review), ..State::hover(d.lit(Spot::Review)) };
            look::select_counted(&mut Paint { marks: &mut d.marks, scale: d.scale }, r, "Review", pending, state, d.theme);
            d.hit(Spot::Review, r);
            let _ = writeln!(d.words, "pr review {r} {}", if pending > 0 { format!("Review {pending}") } else { "Review".to_owned() });
            right = r.x - d.px(page::GAP);
        }
        if all > 0 {
            let r = Rect { x: right - all, width: all, ..at };
            let state = State::hover(d.lit(Spot::AllCommits));
            look::button(&mut Paint { marks: &mut d.marks, scale: d.scale }, r, "All Commits", None, Kind::Plain, state, d.theme);
            d.hit(Spot::AllCommits, r);
            let _ = writeln!(d.words, "pr all-commits {r} All Commits");
        }
    }

    /// The menu of the tabs the row had no room for.
    pub(super) fn tabs_menu(&self, room: Rect, scale: f64) -> Vec<Option<(String, bool, String)>> {
        let Some(page) = &self.page else { return Vec::new() };
        let counts = self.tab_counts(page);
        let shown: Vec<page::Tab<'_>> = TABS.iter().zip(counts).map(|((_, words, _), count)| page::Tab { words, count, bad: false }).collect();
        let chosen = TABS.iter().position(|(tab, ..)| *tab == self.tab);
        let (review, all) = self.row_end_wide(page, scale);
        let slot = review + if all > 0 { all + (page::GAP * scale).round() as i32 } else { 0 };
        let row = page::Row { tabs: &shown, chosen, slot: f64::from(slot) / scale, ..page::Row::default() };
        let laid = page::row_at(self.lay(room, scale).row, &row, scale);
        laid.tabs_folded.iter().filter_map(|&i| TABS.get(i)).map(|(tab, words, word)| Some(((*words).to_owned(), *tab == self.tab, format!("tab:{word}")))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::theme::OLED;
    use crate::projects::host::{Check, Reviewer};

    fn check(name: &str, state: &'static str, required: bool) -> Check {
        Check { name: name.into(), state, required, ..Check::default() }
    }

    /// #128 as GitHub shows it with all its checks passed and no review.
    fn base() -> Page {
        Page {
            id: "PR_1".into(),
            number: 128,
            title: "Skip the frames nothing changed in".into(),
            state: "open",
            author: "dev".into(),
            branch: "ms/skip-idle-frames".into(),
            base: "main".into(),
            head: "3f2a9c1".into(),
            mergeable: "yes",
            review: "none",
            methods: vec![Method::Squash, Method::Merge, Method::Rebase],
            auto_allowed: true,
            write: true,
            viewer: "alex".into(),
            host: "GitHub",
            checks: vec![check("test", "passing", true), check("lint", "passing", true), check("build", "passing", false)],
            branch_ref: "ms/skip-idle-frames".into(),
            ..Page::default()
        }
    }

    fn reviewed(mut page: Page, review: &'static str, state: &'static str) -> Page {
        page.review = review;
        page.reviewers = vec![Reviewer { name: "sam".into(), state }];
        page
    }

    fn failed(mut page: Page) -> Page {
        page.checks[0].state = "failing";
        page
    }

    /// The page as it shows `page` once read: the repository's preferred
    /// method chosen.
    fn shown(page: Page) -> PullPage {
        let mut shown = PullPage::new(Connection::default(), "ws".into(), page.number, String::new());
        shown.method = page.methods.first().copied();
        shown.page = Some(page);
        shown
    }

    /// What its head says after the branch, its main action and its plain
    /// buttons.
    fn said(shown: &PullPage) -> Says {
        let standing = shown.standing(shown.page.as_ref().unwrap());
        (standing.bits.into_iter().map(|bit| bit.words).collect(), standing.main, standing.plain)
    }

    /// A main action: what it is, its words, and whether it has an arrow.
    type Main = Option<(Spot, String, bool)>;

    /// What a head says: its bits, its main action, its plain buttons.
    type Says = (Vec<String>, Main, Vec<(Spot, String)>);

    /// A state, its page, and what its head should say.
    type Case<'a> = (&'a str, Page, Vec<&'a str>, Main, Vec<(Spot, &'a str)>);

    /// The computer tells no agent of another branch's pull request, and says
    /// nothing of that in its answer.
    #[test]
    fn what_the_agent_is_told_is_offered_only_where_the_computer_tells_it() {
        let offers = |told: &str| {
            let seen = parse_read(&format!(r#"{{"version":1,"pull":{}{told}}}"#, base().json().text())).unwrap();
            let page = PullPage { tell: seen.tell, ..shown(seen.page.unwrap()) };
            page.more().contains(&Some(("Tell the Agent".into(), "tell")))
        };
        assert!(offers(r#","watch":false,"untold":"","outside":0,"tell":"off","own":true"#));
        assert!(!offers(""));
    }

    fn main(spot: Spot, words: &str, arrow: bool) -> Main {
        Some((spot, words.into(), arrow))
    }

    #[test]
    fn each_state_says_where_it_stands_and_offers_its_one_main_action() {
        let agent = "Ask an Agent";
        let cases: Vec<Case<'_>> = vec![
            ("approved", reviewed(base(), "approved", "approved"), vec!["Approved by sam", "Ready to merge", "All 3 checks passed"], main(Spot::Merge, "Squash and Merge", true), vec![]),
            ("failed", reviewed(failed(base()), "changes", "changes"), vec!["1 of 3 checks failed", "Changes asked for by sam"], main(Spot::Fix, &format!("{agent} to Fix the Checks"), true), vec![]),
            ("changes", reviewed(base(), "changes", "changes"), vec!["Changes asked for by sam", "All 3 checks passed"], main(Spot::Answer, &format!("{agent} to Answer the Review"), true), vec![]),
            (
                "running",
                {
                    let mut page = reviewed(base(), "required", "requested");
                    page.checks[2].state = "running";
                    page
                },
                vec!["Checks are running", "Waiting for a review from sam"],
                main(Spot::Auto, "Merge When Checks Pass", false),
                vec![],
            ),
            (
                "behind",
                reviewed(Page { behind: true, can_update: true, ..base() }, "approved", "approved"),
                vec!["Behind main, which has commits this branch lacks", "All 3 checks passed"],
                main(Spot::Update, "Update Branch", false),
                vec![],
            ),
            (
                "behind with changes asked for",
                reviewed(Page { behind: true, can_update: true, ..base() }, "changes", "changes"),
                vec!["Behind main, which has commits this branch lacks", "Changes asked for by sam"],
                main(Spot::Update, "Update Branch", false),
                vec![],
            ),
            ("conflicts", Page { mergeable: "no", ..base() }, vec!["Conflicts with main"], main(Spot::Conflicts, &format!("{agent} to Resolve the Conflicts"), false), vec![]),
            ("draft", Page { state: "draft", ..base() }, vec!["A draft: not ready for a review yet", "All 3 checks passed"], main(Spot::Ready, "Mark Ready for Review", false), vec![]),
            ("merged", Page { state: "merged", ..base() }, vec!["Merged into main", "All 3 checks passed"], None, vec![(Spot::DeleteBranch, "Delete Branch")]),
            ("closed", Page { state: "closed", ..base() }, vec!["Closed without being merged"], None, vec![(Spot::Reopen, "Reopen"), (Spot::DeleteBranch, "Delete Branch")]),
            ("queue", Page { queue: 2, ..base() }, vec!["In the merge queue, place 2", "All 3 checks passed"], None, vec![(Spot::Dequeue, "Remove from Queue")]),
            (
                "auto",
                {
                    let mut page = Page { auto: Some(Method::Squash), ..base() };
                    page.checks[2].state = "running";
                    page
                },
                vec!["Merges itself once its checks pass (squash)", "Checks are running"],
                None,
                vec![(Spot::AutoOff, "Cancel Auto-Merge")],
            ),
            ("no write", Page { write: false, ..failed(base()) }, vec!["1 of 3 checks failed", "Only people who may write to this repository merge it"], None, vec![]),
        ];
        for (name, page, bits, want_main, want_plain) in cases {
            let merged = page.state == "merged";
            let shown = shown(page);
            let (said_bits, said_main, said_plain) = said(&shown);
            assert_eq!(said_bits, bits, "{name}");
            assert_eq!(said_main, want_main, "{name}");
            let plain: Vec<(Spot, &str)> = said_plain.iter().map(|(spot, words)| (*spot, words.as_str())).collect();
            assert_eq!(plain, want_plain, "{name}");
            // A merged one's tile shows its branch come in.
            assert_eq!(shown.heading(&OLED, 0).tile.0, if merged { Icon::Merged } else { Icon::PullRequest }, "{name}");
        }
        // An agent beside the workspace is named in the asks.
        let mut named = shown(failed(base()));
        named.agent = Some("Claude Code".into());
        assert_eq!(said(&named).1, main(Spot::Fix, "Ask Claude Code to Fix the Checks", true));
    }

    #[test]
    fn a_press_that_waits_for_its_second_asks_in_the_head() {
        let armed = |spot: Spot, anyway: bool, stale: Option<&str>| Armed { spot, at: Instant::now(), head: "3f2a9c1".into(), method: None, stale: stale.map(str::to_owned), anyway };
        // Merge: its method again, in blue; the line stays.
        let mut page = shown(reviewed(base(), "approved", "approved"));
        page.armed = Some(armed(Spot::Merge, false, None));
        let asking = page.standing(page.page.as_ref().unwrap()).asking.unwrap();
        assert!(asking.line.is_none() && asking.words.is_empty() && !asking.danger);
        assert_eq!((asking.go, asking.go_words.as_str()), (Spot::Merge, "Squash and Merge"));
        // Past what holds it: what it goes past, in red, in the line's place.
        let mut page = shown(reviewed(failed(base()), "changes", "changes"));
        page.armed = Some(armed(Spot::Merge, true, None));
        let asking = page.standing(page.page.as_ref().unwrap()).asking.unwrap();
        assert_eq!(asking.words, "1 required check failed and sam asked for changes. Merge anyway?");
        assert_eq!((asking.go, asking.go_words.as_str(), asking.danger), (Spot::Merge, "Squash and Merge Anyway", true));
        // Ground that moved says so where the line stood.
        page.armed = Some(armed(Spot::Merge, true, Some("New commits came to ms/skip-idle-frames since you pressed: press again to merge them too.")));
        let asking = page.standing(page.page.as_ref().unwrap()).asking.unwrap();
        assert!(asking.words.is_empty() && asking.line.as_ref().is_some_and(|line| line.words.starts_with("New commits came")));
        // Close: what it does, and a red Close Pull Request.
        page.armed = Some(armed(Spot::Shut, false, None));
        let asking = page.standing(page.page.as_ref().unwrap()).asking.unwrap();
        assert_eq!(asking.line.map(|line| line.words), Some("This closes #128 on GitHub without merging it. It can be reopened.".to_owned()));
        assert_eq!((asking.go, asking.go_words.as_str(), asking.danger), (Spot::Shut, "Close Pull Request", true));
        // The head draws it: the question in the line's place, Cancel and
        // the answer where the main action stood, and "…" kept.
        let mut d = Draw { marks: Vec::new(), hits: Vec::new(), words: String::new(), scale: 2., theme: &OLED, hover: None, held: None, outside_at: None };
        page.armed = Some(armed(Spot::Merge, true, None));
        page.draw_head(&mut d, Rect { x: 0, y: 0, width: 2296, height: 112 }, 0);
        for seam in ["\npr question ", " Merge anyway?\n", "\npr cancel ", "\npr merge ", " Squash and Merge Anyway\n", "\npr more "] {
            assert!(format!("\n{}", d.words).contains(seam), "{seam}: {}", d.words);
        }
        assert!(!d.words.contains("pr fix-main"), "{}", d.words);
    }

    #[test]
    fn a_narrow_head_lets_its_tail_go_then_shortens_the_branch_and_keeps_its_base() {
        let page = shown(reviewed(failed(base()), "changes", "changes"));
        let draw = |width: i32| {
            let mut d = Draw { marks: Vec::new(), hits: Vec::new(), words: String::new(), scale: 2., theme: &OLED, hover: None, held: None, outside_at: None };
            page.draw_head(&mut d, Rect { x: 0, y: 0, width, height: 112 }, 0);
            d.words
        };
        let wide = format!("\n{}", draw(2296));
        let line = |words: &str| words.lines().find(|line| line.starts_with("pr standing ")).unwrap().to_owned();
        assert!(line(&wide).ends_with(" 1 of 3 checks failed · Changes asked for by sam"), "{wide}");
        assert!(wide.contains("\npr fix-main ") && wide.contains("\npr methods ") && wide.contains("\npr more "), "{wide}");
        // As narrow as 852 points: the tail went, and the branch is cut at
        // its end with "into main" kept.
        let mut heading = page.heading(&OLED, 0);
        let laid = heading.lay(Rect { x: 0, y: 0, width: 1704, height: 112 }, 2.);
        assert!(laid.shown(Part::Bit(3)).is_none(), "the tail stays");
        let branch = laid.shown(Part::Bit(0)).unwrap_or_default();
        assert!(branch.ends_with("… into main") && branch.starts_with("ms/skip"), "{branch}");
        // Its main action and "…" stay whole.
        assert!(laid.spots.rect(Part::Main).is_some() && laid.spots.rect(Part::More).is_some());
        // In a narrow pane it says what is asked for and how it stands.
        let mut heading = page.heading(&OLED, 0);
        let laid = heading.lay(Rect { x: 0, y: 0, width: 960, height: 112 }, 2.);
        assert_eq!(heading.main.as_ref().unwrap().1, "Fix the Checks");
        assert_eq!(laid.shown(Part::Bit(0)), Some("1 of 3 checks failed"));
    }
}

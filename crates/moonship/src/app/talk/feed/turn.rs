//! A turn in the feed. While it runs all that is said and done in it stands
//! there; once it is over one line stands for the work, which opens to it,
//! and the words that stay of it. Turns its agent began by itself, as work it
//! had left going came back, are one with the turn that began that work: one
//! line over them, and the words that count of all. A message sent into a turn
//! parts it: what was done before that is under the line on top, what followed
//! it under one of its own.

use super::super::pulls;
use super::*;
use crate::chat::js::J;
use crate::settings::hides::RowKind;

/// From how many letters on words that were said before an agent went on by
/// itself are an answer, and stay in sight. Shorter ones said how things
/// stood.
const ANSWER: usize = 120;

/// One turn of those that are shown as one, its items, and what stands
/// between it and the one before.
pub(super) struct Part<'a> {
    pub turn: &'a Item,
    pub before: Vec<&'a Item>,
    pub inside: Vec<&'a Item>,
}

/// What was done of turns that are over before a message sent into them, or
/// after one to the next: how long that took and how many steps it has.
#[derive(Default)]
struct Leg<'a> {
    /// The message it follows; none of the first.
    from: Option<&'a Item>,
    ms: f64,
    steps: usize,
    /// How many of those are wrong still, where that is told.
    failed: Option<usize>,
}

impl Leg<'_> {
    /// Takes in as much as `told` says of it.
    fn add(&mut self, told: &J) {
        let count = |key: &str| told.num(key).filter(|n| *n >= 0.);
        self.ms += count("ms").unwrap_or_default();
        self.steps = self.steps.saturating_add(count("steps").unwrap_or_default() as usize);
        if let Some(failed) = count("failed") {
            self.failed = Some(self.failed.unwrap_or_default().saturating_add(failed as usize));
        }
    }
}

/// `parts` by the messages sent into them, as their program tells it; one leg
/// alone where nothing was sent, or nothing is told of it. `whole` is what the
/// program tells of all of them together, `steps` how many one has that was
/// parted by none.
fn legs<'a>(parts: &[Part<'a>], whole: Option<&J>, steps: impl Fn(&Part<'a>) -> usize) -> Vec<Leg<'a>> {
    let sent = |id: Option<&str>| parts.iter().flat_map(|part| &part.inside).copied().find(|item| Some(item.id.as_str()) == id && item.kind == "user");
    let mut legs = vec![Leg::default()];
    for part in parts {
        let told = part.turn.j.arr("parts");
        if told.is_empty()
            && let Some(leg) = legs.last_mut()
        {
            let before = leg.steps;
            leg.add(&part.turn.j);
            leg.steps = before + steps(part);
        }
        for told in told {
            if let Some(from) = sent(told.str("from")) {
                legs.push(Leg { from: Some(from), ..Leg::default() });
            }
            if let Some(leg) = legs.last_mut() {
                leg.add(told);
            }
        }
    }
    // With the waiting between them, and to the true end.
    for told in whole.map_or(&[][..], |whole| whole.arr("parts")) {
        if let Some(leg) = legs.iter_mut().find(|leg| leg.from.is_some_and(|from| told.str("from") == Some(&from.id))) {
            *leg = Leg { from: leg.from, ..Leg::default() };
            leg.add(told);
        }
    }
    legs
}

/// What a turn is told as that goes on with others: the first of them, else
/// itself.
fn first_of(turn: &Item) -> &str {
    turn.j.str("joins").unwrap_or(&turn.id)
}

/// Who stopped a turn where that was a program and no person, who knows it: a
/// Terminal by its number, an agent by its name.
fn stopper(turn: &J) -> Option<String> {
    let who = turn.get("stopper")?;
    let terminal = who.num("terminal").filter(|number| *number >= 1.).map(|number| format!("Terminal {number}"));
    let named = || who.str("name").map(|name| visible(name.trim())).filter(|name| !name.is_empty());
    Some(terminal.or_else(named).unwrap_or_else(|| "an agent".to_owned()))
}

/// Whether a note says what a turn began for that no message began.
pub(super) fn is_why(item: &Item) -> bool {
    item.kind == "note" && item.str("of") == "why"
}

/// The turns of a conversation, by the first held of those that are shown as
/// one, and the items besides that have their place in them.
pub(super) fn turns(c: &Conversation) -> (HashMap<&str, Vec<Part<'_>>>, HashSet<&str>) {
    // Each turn's items, wherever they lie: a message that waits may come
    // between them. A step at work from before all this is only counted.
    let items = || c.items.iter().filter(|item| !c.alone(item));
    let mut inside: HashMap<&str, Vec<&Item>> = items().filter(|item| item.kind == "turn").map(|turn| (turn.id.as_str(), Vec::new())).collect();
    let known: HashSet<&str> = inside.keys().copied().collect();
    for item in items() {
        if let Some(list) = item.turn.as_deref().and_then(|turn| inside.get_mut(turn)) {
            list.push(item);
        }
    }
    let (mut turns, mut firsts): (HashMap<&str, Vec<Part>>, HashMap<&str, &str>) = (HashMap::new(), HashMap::new());
    let (mut before, mut placed): (Vec<&Item>, HashSet<&str>) = (Vec::new(), HashSet::new());
    for item in items().filter(|item| item.inside.is_none()) {
        if item.kind != "turn" {
            // No turn goes on with one of the conversation before.
            if crate::app::talk::anew::begins(item) {
                firsts.clear();
            }
            let waits = item.kind == "user" && item.str("state") == "waiting";
            if !waits && !item.turn.as_deref().is_some_and(|turn| known.contains(turn)) {
                before.push(item);
            }
            continue;
        }
        let first = *firsts.entry(first_of(item)).or_insert(&item.id);
        let mut between = std::mem::take(&mut before);
        if first == item.id {
            // What came before the first held stands over it, but for why it
            // went on, which is of those it goes on with.
            between.retain(|item| is_why(item));
            if item.j.get("joins").is_none() {
                between.clear();
            }
        }
        placed.extend(between.iter().map(|item| item.id.as_str()));
        turns.entry(first).or_default().push(Part { turn: item, before: between, inside: inside.remove(item.id.as_str()).unwrap_or_default() });
    }
    (turns, placed)
}

/// The turns shown as one with `turn`, the first of them first.
pub fn together(c: &Conversation, turn: &str) -> Vec<String> {
    let Some(first) = c.get(turn).map(first_of) else { return vec![turn.to_owned()] };
    c.items.iter().filter(|item| item.kind == "turn" && first_of(item) == first).map(|item| item.id.clone()).collect()
}

/// Words the agent said itself.
fn says(item: &Item) -> bool {
    item.kind == "text" && item.inside.is_none() && !silent(item)
}

impl<'a> Part<'a> {
    fn num(&self, key: &str) -> Option<f64> {
        self.turn.j.num(key).filter(|n| *n >= 0.)
    }

    /// Which of its words stay in sight as it folds: as its program tells it,
    /// else its last, and what was answered to each thing said into it.
    /// `followed`: more was said in one after it.
    fn keeps(&self, followed: bool) -> HashSet<&'a str> {
        if let Some(J::Arr(told)) = self.turn.j.get("keeps") {
            return told.iter().filter_map(J::as_str).collect();
        }
        let page = |item: &&&'a Item| item.kind == "text" && item.inside.is_none() && item.j.get("app").is_some();
        let pages = self.inside.iter().filter(page).map(|item| item.id.as_str());
        let last = self.inside.iter().rfind(|item| says(item) && !page(item)).filter(|item| !followed || item.str("text").trim().chars().count() >= ANSWER);
        answers(&self.inside).into_iter().map(|at| self.inside[at].id.as_str()).chain(last.map(|item| item.id.as_str())).chain(pages).collect()
    }
}

/// From where the first of `parts` began to where the last ended.
fn all_took(parts: &[Part]) -> Option<f64> {
    let [first, .., last] = parts else { return parts.first()?.num("ms") };
    let through = || Some(last.num("began").filter(|began| *began > 0.)? + last.num("ms")? - first.num("began").filter(|began| *began > 0.)?);
    through().filter(|ms| *ms >= 0.).or_else(|| Some(parts.iter().filter_map(|part| part.num("ms")).sum::<f64>()).filter(|ms| *ms > 0.))
}

/// Which of `parts` tells what ran in all of them, and what: the last that
/// tells how tests, a build or checks went, which was before the last change
/// where files changed after it.
fn all_ran<'a>(parts: &[Part<'a>]) -> Option<(&'a Item, J)> {
    let checked = |ran: &J| matches!(ran.str("line"), Some("failed" | "stale" | "running" | "then" | "none" | "unfinished" | "unknown" | "passed"));
    let told = || parts.iter().enumerate().filter_map(|(k, part)| Some((k, part.turn.j.get("ran")?)));
    let (at, ran) = told().rfind(|(_, ran)| checked(ran)).or_else(|| told().next_back())?;
    let changed = parts[at + 1..].iter().any(|part| part.num("files").is_some_and(|files| files > 0.));
    let mut ran = ran.clone();
    if let Some(was) = ran.str("line").filter(|line| changed && matches!(*line, "passed" | "failed")).map(str::to_owned) {
        ran.set("line", "stale");
        ran.set("was", was);
    }
    Some((parts[at].turn, ran))
}

impl<'a> Builder<'a> {
    /// A turn, or several that are shown as one.
    pub(super) fn turn(&mut self, parts: &[Part<'a>]) {
        let Some((last, before)) = parts.split_last() else { return };
        self.wrong = self.wrong_in(parts.iter().flat_map(|part| &part.inside).filter(|item| item.inside.is_none()));
        if last.turn.j.get("end").is_some() {
            self.over(parts, false);
            return;
        }
        if before.is_empty() {
            // For how long it has worked, where that will stand once it is
            // over: over what will fold then.
            let works = !last.inside.iter().all(|item| answers_alone(item) || item.open());
            let label = if self.asks() { Some("Waiting for you".to_owned()) } else { works.then(|| self.so_far(last.turn)).flatten() };
            if let Some(label) = label.filter(|_| !self.opened.shows.said_only()) {
                self.push(last.turn, 0, Kind::Fold, 28., 0., self.width, Body::Fold { label, open: false, warn: self.asks() }, None);
            }
        } else {
            self.over(before, true);
        }
        for item in &last.before {
            self.between(item);
        }
        // Its line opens all that it did, and folds it again: where it stands
        // as one with turns before it, as it opens those.
        let known = self.opened;
        self.all = known.all.contains(&last.turn.id) || before.iter().any(|part| known.turns.contains(&part.turn.id));
        let from = self.rows.len();
        self.run_of(&last.inside, true);
        let folds = self.all || self.rows[from..].iter().any(|row| row.part == 3 && matches!(row.act, Some(Act::Run(_))));
        self.all = false;
        let line = self.rows[..from].iter_mut().rfind(|row| row.id == last.turn.id && row.part == 0);
        if let Some(Row { body: Body::Fold { open, .. }, act: act @ None, .. }) = line.filter(|_| folds && before.is_empty()) {
            *open = known.all.contains(&last.turn.id);
            *act = Some(Act::All(last.turn.id.clone()));
        }
    }

    /// Whether the agent waits for its person.
    fn asks(&self) -> bool {
        self.c.phase() == "asking"
    }

    /// For how long it has been at it since `turn` began.
    fn so_far(&self, turn: &Item) -> Option<String> {
        let began = turn.j.num("began").filter(|began| *began > 0. && *began <= self.now)?;
        Some(format!("Working for {}", took((self.now - began).max(1000.))))
    }

    /// Turns that are over, as one: a line for their work, which opens to it,
    /// and the words that stay. `runs`: another goes on with them now.
    fn over(&mut self, parts: &[Part<'a>], runs: bool) {
        let [first, ..] = parts else { return };
        let known = self.opened;
        self.all = parts.iter().any(|part| known.all.contains(&part.turn.id));
        let (turn, last) = (first.turn, &parts[parts.len() - 1]);
        // Of what is inside a sub-agent only what its person did not allow.
        let own: Vec<&'a Item> = parts.iter().flat_map(|part| part.before.iter().chain(&part.inside)).copied().filter(|item| item.inside.is_none() || refused(item)).collect();
        let opened = parts.iter().any(|part| known.turns.contains(&part.turn.id));
        let lacks = parts.iter().any(|part| self.c.lacks(part.turn));
        // What all come to, where the program says it.
        let whole = turn.j.get("whole").filter(|whole| whole.num("turns") == Some(parts.len() as f64));
        let told = |key: &str| whole.and_then(|whole| whole.num(key)).filter(|n| *n >= 0.);
        let end = last.turn.j.str("end").unwrap_or("done");
        let ms = told("ms").or_else(|| all_took(parts)).filter(|ms| *ms >= 1000.);
        let by = last.turn.j.str("by");
        // One its plan stopped did not fail: it waits for its plan.
        let plan = end == "failed" && by == Some("plan");
        // One a message sent into it cut short (0.29).
        let cut = end == "stopped" && by == Some("message");
        // Its person waits for what it left going, or it goes on already: then
        // it is not over for them.
        let on = runs || turn.j.get("waits").is_some();
        let asks = on && self.asks();
        let label = match (end, ms) {
            _ if asks => "Waiting for you".into(),
            _ if on => self.so_far(turn).unwrap_or("Working".into()),
            _ if plan => crate::plan_stop::fold(ms.map(took)),
            (_, Some(ms)) if cut => format!("Cut short after {}", took(ms)),
            _ if cut => "Cut short".into(),
            ("done", Some(ms)) => format!("Worked for {}", took(ms)),
            ("stopped", ms) if let Some(who) = stopper(&last.turn.j) => ms.map_or_else(|| format!("Stopped by {who}"), |ms| format!("Stopped by {who} after {}", took(ms))),
            ("stopped", Some(ms)) => format!("Stopped after {}", took(ms)),
            ("failed", Some(ms)) => format!("Failed after {}", took(ms)),
            ("stopped", _) => "Stopped".into(),
            ("failed", _) => "Failed".into(),
            // Lost unseen: no time can be told.
            ("unknown", _) => "Cut off".into(),
            _ => "Worked".into(),
        };
        // What it folds: how many steps, as the program told it or once all
        // of them are held; and how many of them are wrong still.
        let counted = |part: &Part| part.inside.iter().filter(|item| item.kind == "step" && item.inside.is_none()).count();
        let steps_of = |part: &Part| part.num("steps").map(|n| n as usize).or_else(|| self.c.steps_of(&part.turn.id)).unwrap_or_else(|| if self.c.follows(part.turn) { counted(part) } else { 0 });
        let steps = told("steps").map_or_else(|| parts.iter().map(steps_of).sum(), |n| n as usize);
        let failed = told("failed").or_else(|| parts.iter().map(|part| part.num("failed")).sum()).map_or(self.wrong.len(), |n| n as usize);
        let label = if steps > 0 { format!("{label} · {}", of_steps(steps)) } else { label } + &of_wrong(failed);
        // It ended well, and nothing came: not a word, nor a step. A command of
        // the agent's own says what it has to say elsewhere.
        let empty = end == "done" && !on && !lacks && steps == 0 && own.iter().any(|item| item.kind == "user") && own.iter().all(|item| item.kind == "user" && !item.str("text").trim_start().starts_with('/') || item.kind == "thought" || item.kind == "text" && !says(item));
        let label = if empty { "No answer came".to_owned() } else { label };
        let messages = known.shows.said_only();
        let last_only = known.shows == Steps::Answers;
        // Folded: what the person said into it and the answer to that, its
        // last words, and what asks for a hand; where what worked is hidden,
        // what went wrong stays in sight too.
        let hides = known.shows == Steps::HideWorked;
        // It did nothing but answer, or compact.
        let idle = !lacks && own.iter().all(|item| answers_alone(item) || is_why(item));
        let keeps: HashSet<&str> = parts.iter().enumerate().flat_map(|(k, part)| part.keeps(parts[k + 1..].iter().any(|part| part.inside.iter().any(|item| says(item))))).collect();
        let words = own.iter().rposition(|item| says(item) && (idle || keeps.contains(item.id.as_str())));
        let right: HashSet<&str> = own.iter().filter(|item| self.put_right(item)).map(|item| item.id.as_str()).collect();
        let went_wrong = |item: &Item| went_wrong(item) && !right.contains(item.id.as_str());
        let shown = |k: usize, item: &Item| match item.kind.as_str() {
            "user" => true,
            "ask" => decided(item) || refused(item),
            "text" => idle && !last_only || keeps.contains(item.id.as_str()) || known.waits(&item.id) || last_only && known.read.contains(&item.id),
            "note" if is_why(item) => false,
            "note" => item.j.get("action").is_some() || matches!(item.str("tone"), "warn" | "bad") && Some(k) > words || matches!(item.str("of"), "cut" | "again") || idle && item.str("of") == "compact" || item.turn.is_none(),
            "step" => hides && went_wrong(item) && Some(k) < words,
            _ => false,
        };
        // A turn that did nothing but answer folds to nothing, nor one that
        // only compacted, whose note stays in sight; one that was stopped,
        // failed or was lost says so, steps or not. Where only messages show,
        // a turn that went well has no line.
        let hidden = end == "done" && !empty && (messages || idle && !on);
        // What the turn left running in the background is in sight until it
        // ends, and what went wrong after its last words.
        let beside = if messages { HashSet::new() } else { agents::stay(&own) };
        let stays = |k: usize, i: &Item| i.kind == "step" && (beside.contains(i.id.as_str()) || doing(i) && (!messages || known.steps.contains(&i.id)) || hides && went_wrong(i) && !doing(i) && Some(k) > words);
        let hid = |k: usize, item: &Item| lies(item, known) && !is_why(item) && !shown(k, item) && !stays(k, item);
        if (!hidden || opened) && !known.plain {
            // Where all it has is in sight, there is nothing to open.
            let opens = opened || lacks || own.iter().enumerate().any(|(k, item)| hid(k, item));
            self.push(turn, 0, Kind::Fold, 28., 0., self.width, Body::Fold { label, open: opened, warn: plan || asks }, opens.then(|| Act::Turn(turn.id.clone())));
        }
        let unloaded = lacks && parts.iter().any(|part| known.unloaded.contains(&part.turn.id));
        let comes = lacks && known.coming.as_ref().is_some_and(|coming| parts.iter().any(|part| part.turn.id == *coming));
        let legs = legs(parts, whole, steps_of);
        let mut left: Vec<&'a Item> = Vec::new();
        let mut from = 0;
        for (n, leg) in legs.iter().enumerate() {
            let next = legs.get(n + 1).and_then(|next| own.iter().position(|item| Some(item.id.as_str()) == next.from.map(|from| from.id.as_str())));
            let to = next.map_or(own.len(), |at| at + 1).max(from);
            let mine = &own[from..to];
            let hid = lacks || mine.iter().enumerate().any(|(k, item)| hid(from + k, item));
            // Where only what was said shows nothing parts a turn.
            let (open, act) = match leg.from.filter(|_| !messages) {
                Some(message) => (known.opens(opened, &message.id), Act::Part(turn.id.clone(), message.id.clone())),
                None => (opened, Act::Turn(turn.id.clone())),
            };
            if let Some(message) = leg.from.filter(|_| !messages && (leg.steps > 0 || hid || open)) {
                // It may go on behind that yet.
                let time = Some(leg.ms).filter(|ms| *ms >= 1000. && !(on && n + 1 == legs.len()));
                let label = time.map_or("Continued".into(), |ms| format!("Continued for {}", took(ms)));
                let failed = leg.failed.unwrap_or_else(|| mine.iter().filter(|item| self.wrong.contains(item.id.as_str())).count());
                let label = if leg.steps > 0 { format!("{label} · {}", of_steps(leg.steps)) } else { label } + &of_wrong(failed);
                self.push(message, 17, Kind::Fold, 28., 0., self.width, Body::Fold { label, open, warn: false }, (open || hid).then(|| act.clone()));
            }
            if open && unloaded && (n == 0 || !opened) {
                self.push(leg.from.unwrap_or(turn), 12, Kind::Divider, DIVIDER, 0., self.width, Body::Unloaded, Some(Act::Again(Some(turn.id.clone()))));
            } else if open && comes && (n == 0 || !opened) {
                let steps = if n == 0 { steps } else { leg.steps };
                let label = if steps > 0 { format!("Opening {}", of_steps(steps)) } else { "Opening".into() };
                self.push(leg.from.unwrap_or(turn), 12, Kind::Divider, DIVIDER, 0., self.width, Body::Divider { label, sizes: String::new(), running: true }, None);
            }
            // While something of it is missing it stands as it did.
            if open && !lacks {
                self.run_of(mine, false);
            } else {
                let steps: Vec<&Item> = mine.iter().copied().filter(|item| item.kind == "step").collect();
                if !messages {
                    self.folded(leg.from.unwrap_or(turn), &steps, &act);
                }
                self.words_of(mine, |k, item| shown(from + k, item));
                left.extend(mine.iter().enumerate().filter(|(k, item)| stays(from + k, item)).map(|(_, item)| *item));
            }
            from = to;
        }
        let answer = own.iter().copied().rfind(|item| says(item));
        // While it goes on that is no end: what it comes to stands under all
        // of it, but what is read of it already stays.
        let reads = |id: &String| known.ran.contains(id) || known.file.contains_key(id) || known.named.contains(id);
        if !runs || parts.iter().any(|part| reads(&part.turn.id)) {
            // A turn that failed or was lost is told once: by the program's
            // note, else by its fold.
            self.came_to(parts, answer, cut);
        } else if let Some(answer) = answer.filter(|answer| self.rows.last().is_some_and(|row| row.id == answer.id)) {
            self.foot(answer, &under::actions(self.c, answer, Under::Answer));
        }
        // What goes on yet stands under all that is over.
        self.each(&left);
    }

    /// What stays in sight of turns that are folded: those of their items
    /// that are `shown`.
    fn words_of(&mut self, own: &[&'a Item], shown: impl Fn(usize, &Item) -> bool) {
        let mut left_out = false;
        // The words in sight last, and what the agent went on for since.
        let (mut said, mut why): (Option<&'a Item>, Option<&'a Item>) = (None, None);
        for (k, &item) in own.iter().enumerate() {
            if !shown(k, item) {
                if is_why(item) {
                    why = said.map(|_| item);
                }
                left_out = true;
                continue;
            }
            if says(item) {
                let on = said.replace(item).filter(|said| said.turn != item.turn && self.rows.last().is_some_and(|row| row.id == said.id));
                if let Some(answer) = on {
                    // It answered, and went on by itself.
                    let actions = under::actions(self.c, answer, Under::Answer);
                    self.foot(answer, &actions);
                } else if left_out && self.last == Some(Kind::Text) {
                    // What it said before the work left out here is not one
                    // text with what it said after.
                    self.y += APART;
                }
                if let Some(why) = why.take() {
                    self.between(why);
                }
                left_out = false;
            }
            self.item(item, 0);
        }
    }

    /// The buttons under an answer, on a line of their own.
    fn foot(&mut self, answer: &Item, actions: &[Action]) {
        let actions = under::fitting(actions, self.width + 6.).unwrap_or(actions.to_vec());
        self.push(answer, 6, Kind::Foot, 24., -6., under::width(&actions), Body::Foot { actions }, None);
    }

    /// What stands between two turns: what the agent went on for by itself is
    /// close under what it said before. What can be done with that shows only
    /// under the pointer, and is on the same line then, so that no gap is left
    /// between them.
    pub(super) fn between(&mut self, item: &'a Item) {
        let foot = self.rows.pop_if(|row| is_why(item) && matches!(row.body, Body::Foot { .. }) && row.x < 0.);
        let Some(mut foot) = foot else { return self.item(item, 0) };
        let how = Lay::Note(self.width - 24.);
        let laid = self.laid(item, 0, how);
        // Its words themselves are let go while it is far from the view.
        let (left, high) = (laid.widest + 14., laid.height.max(20.) + 8.);
        let beside = if let Body::Foot { actions } = &foot.body { under::fitting(actions, self.width - left) } else { None };
        let y = if beside.is_some() { foot.y } else { foot.y + foot.height };
        if let Some(actions) = beside {
            (foot.x, foot.width, foot.height) = (left, under::width(&actions), 28.);
            foot.body = Body::Foot { actions };
        }
        self.rows.push(foot);
        self.rows.push(Row { id: item.id.clone(), part: 0, y, height: high, x: 0., width: self.width, body: Body::Note { laid, tone: "plain".into(), actions: Vec::new() }, act: None, lay: Some(how) });
        (self.y, self.last) = (y + high, Some(Kind::Note));
    }

    /// What stands under a finished turn: what it changed and what ran in it,
    /// a button each, and what can be done with its `last` words; on one line
    /// while there is room, else the last as signs alone, else each under the
    /// other. Under them what ran, opened.
    fn came_to(&mut self, parts: &[Part<'a>], last: Option<&'a Item>, cut: bool) {
        // How far the line under the turn goes, and where it is.
        let mut line: Option<(f64, f64)> = None;
        let ran = all_ran(parts).filter(|(_, ran)| !self.hides_ran(ran)).and_then(|(turn, ran)| Some((turn, ran::said(&ran)?)));
        let button = ran.as_ref().map(|(_, (_, words))| ran::button(words, self.width));
        let turns: Vec<&Item> = parts.iter().map(|part| part.turn).collect();
        match changed::files(&turns) {
            _ if self.opened.hides.has(RowKind::Files) => {}
            Some(files) => {
                let beside = button.as_ref().filter(|(_, _, height)| *height == LINE).map_or(0., |(_, wide, _)| BESIDE + wide);
                self.files(&turns, &files, &mut line, beside);
            }
            // What they changed is not told by name: each says how much.
            None => {
                for Part { turn, inside, .. } in parts {
                    let Some(sum) = several::sum(&turn.j).filter(|sum| sum.files > 0) else { continue };
                    let file = sum.file.clone().or_else(|| only_file(inside).filter(|_| sum.files == 1));
                    self.summed_up(turn, &sum, file, None, Act::Changes(turn.id.clone()), &mut line);
                }
            }
        }
        // Not while its agent works: then the folder may not be done.
        let made = parts.iter().rev().find_map(|part| Some((part.turn, part.turn.made()?)));
        if let Some((turn, made)) = made.filter(|_| !self.c.at_work()) {
            let least = 11. + 14. + 8. + 4. + text::wide(Style::Entry, BECOMES) + 11.;
            let name = page::cut(Style::Tab, &visible(&made.name), (self.width - least).min(NAMED) as i32, 1.);
            let width = least + text::wide(Style::Tab, &name);
            self.under_turn(turn, &mut line, 3, (width, LINE), Body::Becomes { name }, Act::Becomes(turn.id.clone()));
        }
        let open = ran.as_ref().is_some_and(|(turn, _)| self.opened.ran.contains(&turn.id));
        if let (Some((turn, (sign, _))), Some((words, width, height))) = (&ran, button) {
            self.under_turn(turn, &mut line, 10, (width, height), Body::Ran { sign: *sign, words, open }, Act::Ran(turn.id.clone()));
        }
        // What it came to can be copied: beside those, where there is room,
        // else right under them or its words.
        if let (Some(last), Some(row)) = (last, self.rows.last()) {
            let actions = under::actions(self.c, last, Under::Answer);
            let beside = line.and_then(|(y, end)| Some((y, end + BESIDE, under::fitting(&actions, self.width - end - BESIDE)?)));
            if let Some((y, x, actions)) = beside {
                self.rows.push(Row { id: last.id.clone(), part: 6, y, height: LINE, x, width: under::width(&actions), body: Body::Foot { actions }, act: None, lay: None });
            } else if line.is_some() || row.id == last.id || cut && row.id.strip_prefix("cut-") == Some(&parts[parts.len() - 1].turn.id) {
                self.foot(last, &actions);
            }
        }
        self.pressed_file(turns[0]);
        for Part { turn, inside, .. } in parts.iter().filter(|_| open) {
            let Some(ran) = turn.j.get("ran") else { continue };
            let steps = inside.iter().filter(|i| i.kind == "step");
            let pictures = if ran.num("pictures").is_some_and(|n| n > 0.) { steps.flat_map(|step| pictures(step)).collect() } else { Vec::new() };
            let of = ran::Of { turn: &turn.id, access: turn.j.str("access"), pictures, here: self.cache.thumbs, answer: &|told| self.answer_of(told), named: &|name| several::called(&turn.j, name) };
            let (lines, height) = ran::lines(ran, &of, self.width, self.now);
            if !lines.is_empty() {
                self.y += 9.;
                self.push(turn, 11, Kind::Box, height, 0., self.width, Body::WhatRan { lines }, None);
            }
            // What it recorded plays there.
            self.films(turn, (0., self.width), false, &[]);
        }
        self.pulled(parts);
    }

    /// The pull requests they opened, a line each.
    fn pulled(&mut self, parts: &[Part<'a>]) {
        let [first, ..] = parts else { return };
        let all: Vec<&J> = parts.iter().flat_map(|part| part.turn.j.arr(pulls::PULLS)).collect();
        let opens = pulls::opens(&first.turn.id);
        let (lines, left, height) = pulls::lines(&all, &self.c.state, &self.opened.pulls, self.opened.runs.contains(&opens), self.width);
        if !lines.is_empty() {
            self.y += 9.;
            self.push(first.turn, 16, Kind::Box, height, 0., self.width, Body::Pulls { lines, left }, None);
        }
    }

    /// A button under a finished turn: beside those before it, which end where
    /// `line` says, while there is room for it.
    pub(super) fn under_turn(&mut self, turn: &Item, line: &mut Option<(f64, f64)>, part: u8, (width, height): (f64, f64), body: Body, act: Act) {
        match *line {
            Some((y, end)) if height == LINE && end + BESIDE + width <= self.width => {
                let x = end + BESIDE;
                self.rows.push(Row { id: turn.id.clone(), part, y, height, x, width, body, act: Some(act), lay: None });
                *line = Some((y, x + width));
            }
            _ => {
                // Under those, close as they are one.
                if line.is_some() {
                    self.y += BESIDE - self.space(Kind::Summary);
                }
                self.push(turn, part, Kind::Summary, height, 0., width, body, Some(act));
                // Beside one of two lines stands nothing.
                *line = Some((self.y - height, if height == LINE { width } else { f64::INFINITY }));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{conversation, kinds};
    use super::*;

    const LONG: &str = "The search is quick now and opens the right city. There were two faults, and both are mended in the web and on the phone.";

    /// A message, and a turn for it that left work going, which is told as
    /// `first` says and said `words` at its end.
    fn asked(first: &str, words: &str) -> String {
        format!(
            r#"{{"id":"u","kind":"user","at":1,"text":"Mend the search","state":"sent"}},{{"id":"t1","kind":"turn","at":2,"began":1000,"ms":16000,"end":"done"{first}}},{{"id":"a1","kind":"step","turn":"t1","at":3,"verb":"agent","what":"Look at the cache","state":"done","background":true}},{{"id":"s1","kind":"step","turn":"t1","at":4,"verb":"run","title":"Ran","what":"make","state":"done"}},{{"id":"x1","kind":"text","turn":"t1","at":5,"text":"{words}"}}"#
        )
    }

    /// The turn its agent began by itself as `n` came back, with a step.
    fn woke(n: usize, told: &str, words: &str) -> String {
        let at = 10 * n;
        format!(
            r#",{{"id":"w{n}","kind":"note","at":{at},"of":"why","tone":"plain","text":"“Part {n}” ended."}},{{"id":"t{n}","kind":"turn","at":{},"began":{}000{told}}},{{"id":"s{n}","kind":"step","turn":"t{n}","at":{},"verb":"read","title":"Read","what":"{n}.rs","state":"done"}},{{"id":"x{n}","kind":"text","turn":"t{n}","at":{},"text":"{words}"}}"#,
            at + 1, at + 1, at + 2, at + 3
        )
    }

    const JOINS: &str = r#","ms":4000,"end":"done","joins":"t1""#;

    fn told(items: &[String], state: &str) -> Conversation {
        conversation(&[&format!(r#"{{"n":1,"set":[{}],"state":{state}}}"#, items.concat())])
    }

    /// The words of its rows, each on one line, but for the buttons under
    /// answers.
    fn shown(built: &Built) -> Vec<String> {
        built.rows.iter().filter(|row| !matches!(row.body, Body::Foot { .. })).map(|row| words(row).replace('\n', " ")).collect()
    }

    fn said(items: &[String], opened: &Opened) -> Vec<String> {
        shown(&build(&told(items, "{}"), &mut Cache::default(), opened, 700., 61_000.))
    }

    #[test]
    fn turns_begun_as_work_came_back_are_one_with_the_turn_that_left_it_going() {
        let opened = Opened::default();
        let short = "The web is mended. I wait for the reports.";
        // How things stood on the way is in the fold, with what set each
        // going; from where the first began to where the last ended.
        let all = [asked("", short), woke(2, JOINS, "The same as mine."), woke(3, JOINS, LONG)];
        assert_eq!(said(&all, &opened), ["Mend the search", "Worked for 34 s · 4 steps", LONG]);
        // Opened it has all of it, in its order.
        let open = Opened { turns: ["t1", "t2", "t3"].map(str::to_owned).into(), ..Opened::default() };
        assert_eq!(said(&all, &open)[1..], ["Worked for 34 s · 4 steps", "Look at the cache Sub-agent", "Ran make", short, "“Part 2” ended.", "Read 2.rs", "The same as mine.", "“Part 3” ended.", "Read 3.rs", LONG]);
        // One that did not go on with it stands by itself, as from a program
        // that does not tell it.
        let apart = [asked("", short), woke(2, r#","ms":4000,"end":"done""#, "The same as mine.")];
        assert_eq!(said(&apart, &opened)[1..], ["Worked for 16 s · 2 steps", short, "“Part 2” ended.", "Worked for 4 s · 1 step", "The same as mine."]);
        // The first of them may not be held yet.
        assert_eq!(said(&[woke(2, JOINS, "The same.")[1..].to_owned(), woke(3, JOINS, LONG)], &opened), ["Worked for 14 s · 2 steps", LONG]);
    }

    #[test]
    fn an_answer_stays_whatever_was_said_after_it_and_no_gap_is_left_between() {
        let all = [asked("", LONG), woke(2, JOINS, "The phone is mended too."), woke(3, JOINS, "All reports are in.")];
        let built = build(&told(&all, "{}"), &mut Cache::default(), &Opened::default(), 700., 61_000.);
        assert_eq!(kinds(&built), ["bubble", "fold Worked for 34 s · 4 steps", "text", "foot", "Note", "text", "foot"]);
        assert_eq!(shown(&built)[2..], [LONG, "“Part 3” ended.", "All reports are in."]);
        // What can be done with the answer is beside what came between.
        let [.., answer, foot, why, last, _] = built.rows.as_slice() else { panic!() };
        assert!(foot.y == why.y && foot.height == why.height && foot.x > 60. && foot.x + foot.width <= 700., "{foot:?} {why:?}");
        assert!(why.y - (answer.y + answer.height) < 5. && last.y - (why.y + why.height) < 9.);
        // Also where its words were let go meanwhile, far from the view.
        let mut cache = Cache::default();
        let mut foot_of = |far: bool| {
            let conversation = told(&all, "{}");
            assert!(!far || cache.far(&why.id, 0).is_some());
            let built = build(&conversation, &mut cache, &Opened::default(), 700., 61_000.);
            let foot = built.rows.iter().rfind(|row| row.y == why.y && matches!(row.body, Body::Foot { .. })).unwrap();
            (foot.x, foot.width)
        };
        assert_eq!([foot_of(false), foot_of(true)], [(foot.x, foot.width); 2]);
        // Its program may know better what stays.
        let keeps = |ids: &str| r#","keeps":["#.to_owned() + ids + "]";
        let all = [asked(&keeps(""), LONG), woke(2, &(JOINS.to_owned() + &keeps(r#""x2""#)), "The phone is mended too."), woke(3, &(JOINS.to_owned() + &keeps(r#""x3""#)), "All reports are in.")];
        assert_eq!(said(&all, &Opened::default())[2..], ["The phone is mended too.", "“Part 3” ended.", "All reports are in."]);
        // In a pane with no room for both they are one under the other.
        let built = build(&told(&[asked("", LONG), woke(2, JOINS, "So.")], "{}"), &mut Cache::default(), &Opened::default(), 150., 61_000.);
        assert!(built.rows.windows(2).all(|two| two[0].y + two[0].height <= two[1].y), "{:?}", built.rows);
    }

    #[test]
    fn while_one_of_them_runs_the_line_goes_on_counting_and_what_it_does_stands_open() {
        let (opened, state) = (Opened::default(), r#"{"phase":"working"}"#);
        let runs = [asked("", "I wait for the reports."), woke(2, JOINS, "The same as mine."), woke(3, r#","joins":"t1""#, "Now the phone.")];
        let shown = |items: &[String], state: &str| shown(&build(&told(items, state), &mut Cache::default(), &opened, 700., 61_000.));
        assert_eq!(shown(&runs, state)[1..], ["Working for 1 m · 3 steps", "The same as mine.", "“Part 3” ended.", "Read 3.rs", "Now the phone."]);
        assert_eq!(shown(&runs, r#"{"phase":"asking"}"#)[1], "Waiting for you · 3 steps");
        // It is not over for its person while it waits for what it left going.
        let waits = [asked(r#","waits":{"agents":1,"since":17000}"#, "I wait for the reports.")];
        assert_eq!(shown(&waits, state)[1..], ["Working for 1 m · 2 steps", "I wait for the reports."]);
        // What all come to, as the program counts it.
        let whole = [asked(r#","whole":{"turns":2,"ms":90000,"steps":31,"failed":1}"#, "I wait."), woke(2, JOINS, LONG)];
        assert_eq!(shown(&whole, "{}")[1..], ["Worked for 1 m 30 s · 31 steps · 1 failed", LONG]);
        // Where only messages show there is no line.
        let messages = Opened { shows: Steps::Messages, ..Opened::default() };
        assert_eq!(said(&runs[..2], &messages), ["Mend the search", "The same as mine."]);
    }

    #[test]
    fn what_it_comes_to_stands_at_its_end_and_never_in_the_middle_of_it() {
        let ran = r#","files":2,"add":3,"del":1,"ran":{"line":"passed","about":"tests","n":41}"#;
        let shown = |items: &[String], opened: &Opened| kinds(&build(&told(items, r#"{"phase":"working"}"#), &mut Cache::default(), opened, 700., 61_000.));
        let end = ["summary 2", "ran 41 tests passed", "foot"].map(str::to_owned);
        // It waits for what it left going: that is the end so far.
        let first = asked(&(ran.to_owned() + r#","waits":{"agents":1,"since":17000}"#), "I wait for the reports.");
        assert!(shown(std::slice::from_ref(&first), &Opened::default()).ends_with(&end));
        // It goes on: only its words can be copied there, under the pointer.
        let mut both = vec![first, woke(2, r#","joins":"t1""#, "Now the phone.")];
        assert_eq!(shown(&both, &Opened::default())[2..5], ["text", "foot", "Note"]);
        assert!(!shown(&both, &Opened::default()).iter().any(|row| end[..2].contains(row)));
        // What one reads of it is not taken away.
        let reads = Opened { ran: ["t1".to_owned()].into(), ..Opened::default() };
        assert!(shown(&both, &reads).contains(&format!("{} open", end[1])));
        both[1] = woke(2, JOINS, LONG);
        assert!(shown(&both, &Opened::default()).ends_with(&end));
    }

    #[test]
    fn what_ran_in_all_of_them_is_told_once_and_by_the_last_word_on_it() {
        let ran = |first: &str, second: &str| {
            let all = [asked(first, "I wait."), woke(2, &(JOINS.to_owned() + second), LONG)];
            kinds(&build(&told(&all, "{}"), &mut Cache::default(), &Opened::default(), 700., 61_000.))[3..].to_vec()
        };
        let passed = r#","ran":{"line":"passed","about":"tests","n":41}"#;
        assert_eq!(ran(passed, ""), ["ran 41 tests passed", "foot"]);
        assert_eq!(ran(passed, r#","files":1,"add":2,"del":1,"ran":{"line":"untested"}"#), ["summary 1", "ran Tests passed before the last change", "foot"]);
        assert_eq!(ran(r#","ran":{"line":"failed","about":"tests","n":2,"of":41}"#, passed), ["ran 41 tests passed", "foot"]);
        assert_eq!(ran("", r#","files":1,"add":2,"del":1,"ran":{"line":"untested"}"#), ["summary 1", "ran No tests ran", "foot"]);
    }

    #[test]
    fn what_a_hook_had_it_add_to_its_answer_stays_with_that() {
        let items = [
            r#"{"id":"u","kind":"user","at":1,"text":"Hi","state":"sent"},{"id":"t1","kind":"turn","at":2,"began":1000,"ms":2000,"end":"done"},{"id":"x1","kind":"text","turn":"t1","at":3,"text":"Hello."}"#.to_owned(),
            r#",{"id":"w2","kind":"note","at":4,"of":"why","by":"hook","tone":"plain","text":"A hook asked it to go on."},{"id":"t2","kind":"turn","at":5,"began":4000,"ms":2000,"end":"done","joins":"t1"},{"id":"x2","kind":"text","turn":"t2","at":6,"text":"All is well."}"#.to_owned(),
        ];
        // Nothing was done: nothing folds, and there is no line to open.
        assert_eq!(said(&items, &Opened::default()), ["Hi", "Hello.", "A hook asked it to go on.", "All is well."]);
    }

    /// A turn into which two messages were sent and one more that came right
    /// behind the first, told as `more` says.
    fn steered(more: &str) -> Vec<String> {
        let says = |id: &str, at: usize, text: &str| format!(r#",{{"id":"{id}","kind":"text","turn":"t1","at":{at},"text":"{text}"}}"#);
        let user = |id: &str, at: usize, text: &str| format!(r#",{{"id":"{id}","kind":"user","turn":"t1","at":{at},"text":"{text}","state":"sent"}}"#);
        let step = |id: &str, at: usize, what: &str, state: &str| format!(r#",{{"id":"{id}","kind":"step","turn":"t1","at":{at},"verb":"run","title":"Ran","what":"{what}","state":"{state}"}}"#);
        vec![
            format!(r#"{{"id":"u","kind":"user","at":1,"text":"Mend the search","state":"sent"}},{{"id":"t1","kind":"turn","at":2,"began":1000,"ms":300000,"end":"done","keeps":["x1","x2","x3"]{more}}}"#),
            step("s1", 3, "make", "done"),
            says("x1", 4, LONG),
            user("m1", 5, "And the phone"),
            user("m2", 6, "On both kinds"),
            says("x2", 7, "Both, then."),
            step("s2", 8, "gradlew test", "failed"),
            step("s3", 9, "xcodebuild", "done"),
            user("m3", 10, "Write it down"),
            step("s4", 11, "git commit", "done"),
            says("x3", 12, "It is written down."),
        ]
    }

    const PARTS: &str = r#","steps":4,"failed":1,"parts":[{"ms":90000,"steps":1},{"from":"m2","ms":150000,"steps":2,"failed":1},{"from":"m3","ms":60000,"steps":1}]"#;

    #[test]
    fn what_followed_a_message_sent_into_a_turn_is_under_that_and_opens_alone() {
        let folded = ["Mend the search", "Worked for 5 m · 4 steps · 1 failed", LONG, "And the phone", "On both kinds", "Continued for 2 m 30 s · 2 steps · 1 failed", "Both, then.", "Write it down", "Continued for 1 m · 1 step", "It is written down."];
        assert_eq!(said(&steered(PARTS), &Opened::default()), folded);
        // One opens what is between its message and the next.
        let open = |how: &[Act]| {
            let mut opened = Opened::default();
            how.iter().for_each(|act| _ = opened.toggle(act));
            said(&steered(PARTS), &opened)[1..].to_vec()
        };
        let (all, second) = (Act::Turn("t1".into()), Act::Part("t1".into(), "m2".into()));
        assert_eq!(open(std::slice::from_ref(&second)), [&folded[1..7], &["Ran gradlew test failed", "Ran xcodebuild"], &folded[7..]].concat());
        // The line on top opens all of it, in its order, and each of the
        // others shuts its own again.
        assert_eq!(open(std::slice::from_ref(&all)), [&[folded[1], "Ran make"], &folded[2..7], &["Ran gradlew test failed", "Ran xcodebuild"], &folded[7..9], &["Ran git commit", folded[9]]].concat());
        assert_eq!(open(&[all, second]), [&[folded[1], "Ran make"], &folded[2..9], &["Ran git commit", folded[9]]].concat());
        // A program that does not tell it: all of it under the line on top.
        assert_eq!(said(&steered(""), &Opened::default()), [&["Mend the search", "Worked for 5 m · 4 steps · 1 failed"], &folded[2..5], &folded[6..8], &folded[9..]].concat());
        // Where only what was said shows no line parts it.
        let messages = Opened { shows: Steps::Messages, ..Opened::default() };
        assert_eq!(said(&steered(PARTS), &messages), [&folded[..1], &folded[2..5], &folded[6..8], &folded[9..]].concat());
    }

    #[test]
    fn what_followed_a_message_goes_on_in_the_turns_its_agent_began_by_itself() {
        let parts = r#","steps":3,"parts":[{"ms":90000,"steps":1},{"from":"m2","ms":60000,"steps":2}]"#;
        let mut first = steered(parts);
        first.truncate(8);
        let mut items = first.clone();
        items.push(woke(5, JOINS, "The same as mine."));
        // How many steps it has in both; the time is the program's to tell.
        assert_eq!(said(&items, &Opened::default())[5], "Continued for 1 m 4 s · 3 steps · 1 failed");
        items[0] = steered(&(parts.to_owned() + r#","whole":{"turns":2,"ms":400000,"steps":4,"parts":[{"ms":90000,"steps":1},{"from":"m2","ms":310000,"steps":3}]}"#)).swap_remove(0);
        assert_eq!(said(&items, &Opened::default())[1..], ["Worked for 6 m 40 s · 4 steps · 1 failed", LONG, "And the phone", "On both kinds", "Continued for 5 m 10 s · 3 steps · 1 failed", "Both, then.", "“Part 5” ended.", "The same as mine."]);
        // While it goes on that has no end yet.
        first[0] = steered(&(parts.to_owned() + r#","waits":{"agents":1,"since":9000}"#)).swap_remove(0);
        assert_eq!(said(&first, &Opened::default())[1..6], ["Working for 1 m · 3 steps · 1 failed", LONG, "And the phone", "On both kinds", "Continued · 2 steps · 1 failed"]);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_press_opens_and_shuts_all_of_them() {
        use super::super::super::asking::tests::heard::{chat, hears};
        use super::super::super::view::Hit;
        let mut talk = chat();
        hears(&mut talk, &[format!(r#"{{"n":2,"set":[{}]}}"#, [asked("", "I wait."), woke(2, JOINS, "So."), woke(3, JOINS, LONG)].concat())]);
        let press = Hit::Act(Act::Turn("t1".into()));
        talk.press(&press);
        assert_eq!(talk.opened.turns.len(), 3);
        // One more came back since: a press shuts it with the others.
        hears(&mut talk, &[format!(r#"{{"n":3,"set":[{}]}}"#, &woke(4, JOINS, LONG)[1..])]);
        talk.press(&press);
        assert!(talk.opened.turns.is_empty());
        talk.open_turn("t3");
        assert_eq!(talk.opened.turns.len(), 4);
    }

    /// What a search or What Ran goes to is in sight, wherever it lies.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_line_on_top_opens_and_shuts_what_followed_each_message_too() {
        use super::super::super::asking::tests::heard::{chat, hears};
        use super::super::super::view::Hit;
        let mut talk = chat();
        let (part, all) = (Hit::Act(Act::Part("t1".into(), "m2".into())), Hit::Act(Act::Turn("t1".into())));
        hears(&mut talk, &[format!(r#"{{"n":2,"set":[{}]}}"#, steered(PARTS).concat())]);
        talk.press(&part);
        assert!(talk.stands_open("t1") && talk.opened.turns.is_empty());
        talk.press(&all);
        assert!(talk.opened.followed.is_empty() && talk.opened.turns.len() == 1);
        talk.press(&part);
        talk.open_turn("t1");
        assert!(talk.opened.followed.is_empty());
        talk.press(&part);
        talk.press(&all);
        assert!(!talk.stands_open("t1"));
    }
}

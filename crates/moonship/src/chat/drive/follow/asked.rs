//! Claude Code's own questions on a card, and the answer to one: pressed and
//! typed in the Terminal as a person would, each key once the screen shows
//! what the one before it did.
use super::allows::ANOTHER as ELSE;
use super::{Follow, HELD, SHOWS, pasted, shows};
use crate::chat::drive::alone::{AGAIN, TRIES};
use crate::chat::drive::asks::{self, Asks, Question, Sight};
use crate::chat::drive::claude::{allow_card, choice_id};
use crate::chat::drive::closed;
use crate::chat::drive::watch::{SEEN, Wrote};
use crate::chat::drive::{Driver, Event, plan_file};
use crate::chat::js::J;
use std::time::{Duration, Instant};

/// How often the screen is looked at for what a key did.
const LOOK: Duration = Duration::from_millis(15);
/// Claude Code drops a Return that comes too soon after a paste into one of
/// its dialogs: some at 30 ms, none from 60 ms on.
const PASTED: Duration = Duration::from_millis(150);
const UNSENT: &str = "There is an unsent answer in the Terminal.";
const NOT_TAKEN: &str = "The Terminal did not take the answer.";

/// What the screen shows while a dialog is answered.
enum Seen {
    /// The same still, as it is now.
    Same(Asks),
    /// The next of the questions asked at once, or what was answered.
    Next(Asks),
    /// Only part of it, with what is in sight of the words typed there.
    Cut(Sight),
    /// Part of another, which cannot be read.
    Other,
    Gone,
}

impl Seen {
    /// It was answered: neither it nor a part of it is there.
    fn over(&self) -> bool {
        matches!(self, Seen::Next(_) | Seen::Other | Seen::Gone)
    }
}

/// Whether the words in a field of the Terminal are `words`, as an answer
/// that was typed and did not go left them there.
fn written(field: &str, words: &str) -> bool {
    let close = |words: &str| words.split_whitespace().collect::<String>();
    !words.is_empty() && close(field) == close(words)
}

/// Words without what a screen changes of them.
pub(super) fn plain(words: &str) -> String {
    words.chars().filter(|c| c.is_alphanumeric()).collect()
}

impl Follow {
    /// The card of what one of Claude Code's own dialogs asks: another one
    /// for another question, with no Status report between.
    pub(super) fn dialog(&mut self, asks: Asks) {
        // Another plan with the same answers is another ask.
        let mut plan = match &asks {
            Asks::Plan(_, shown) => self.plan(shown),
            _ => None,
        };
        let before = self.shown.replace(asks.clone());
        let same = before.as_ref().is_some_and(|before| before.same(&asks));
        // What is typed under it pushes it out of sight, all of it or so much
        // that the rest does not tell: it is the same one.
        if same && plan.is_none() && matches!(&asks, Asks::Plan(asked, _) if !asked.own.name.is_empty()) {
            plan.clone_from(&self.planned);
        }
        if same && plan == self.planned {
            return;
        }
        // A card the Status's words made is of the same ask.
        let told = self.card.take_if(|_| before.is_none()).and_then(|card| card.str("id").map(str::to_owned));
        self.asked_there();
        self.asked += 1;
        let id = told.unwrap_or_else(|| format!("ask-{}-{}", self.told.reports, self.asked));
        (self.held, self.looking, self.menu) = (None, None, None);
        let mut card = J::obj().with("id", id).with("kind", "ask").with("state", "open");
        let one = |id: usize, name: &str| J::obj().with("id", id.to_string()).with("name", name);
        match &asks {
            Asks::Question(question) => {
                let choices: Vec<J> = question
                    .choices
                    .iter()
                    .enumerate()
                    .map(|(k, choice)| {
                        let named = J::obj().with("id", choice_id(k)).with("name", choice.name.as_str());
                        if choice.about.is_empty() { named } else { named.with("about", choice.about.as_str()) }
                    })
                    .collect();
                let mut first = J::obj().with("id", "q1").with("title", question.title.as_str()).with("own", true).with("choices", J::Arr(choices));
                if question.many {
                    first.set("many", true);
                }
                card = card.with("of", "choose").with("title", question.title.as_str()).with("questions", J::Arr(vec![first]));
                if question.heads.is_empty() {
                    // With no other to go on to, not answering it stops Claude.
                    card.set("skip", "stop");
                } else {
                    card = card.with("number", (question.at + 1) as f64).with("count", question.heads.len() as f64);
                }
            }
            Asks::Review(said) => {
                let choices = vec![one(1, "Submit Answers").with("main", true), one(2, "Cancel").with("no", true)];
                card = card.with("of", "allow").with("title", "Send these answers?").with("why", said.join("\n")).with("choices", J::Arr(choices));
            }
            Asks::Plan(asked, _) => {
                // It stands in the conversation, over the card.
                let planned = plan.as_deref().map(|plan| self.reader.planned(plan));
                if let Some(id) = planned.as_ref().and_then(|planned| planned.str("id")) {
                    card.set("plan", id);
                }
                if let Some(planned) = &planned {
                    self.stands(planned);
                }
                self.events.extend(planned.map(Event::Set));
                let mut choices: Vec<J> = asked.choices.iter().enumerate().map(|(k, choice)| one(k + 1, &choice.name).with(if k == 0 { "main" } else { "standing" }, true)).collect();
                choices.push(one(choices.len() + 1, "Keep Planning").with("no", true));
                card = allow_card(card, "ExitPlanMode", &J::obj(), None, None, &self.told.folder);
                // Answered here only where the plan can be read here.
                card.set("choices", J::Arr(if plan.is_some() { choices } else { Vec::new() }));
            }
        }
        self.planned = plan;
        if let Some(turn) = self.reader.turn() {
            card.set("turn", turn);
        }
        // A question is answered here; the way to the Terminal comes with it
        // only once an answer did not go.
        if !matches!(asks, Asks::Question(_)) {
            card.set("action", J::obj().with("id", "terminal").with("name", "Show Terminal"));
        }
        self.stands(&card);
        self.events.push(Event::Set(card.clone()));
        self.card = Some(card);
    }

    /// An answer to the question on the card did not go: it has the way to
    /// the Terminal from now on.
    fn refused(&mut self) {
        if let Some(card) = self.card.as_mut().filter(|card| card.get("action").is_none()) {
            card.set("action", J::obj().with("id", "terminal").with("name", "Show Terminal"));
            self.events.push(Event::Set(card.clone()));
        }
    }

    /// The plan Claude Code asks to start on, from the file it keeps it in,
    /// if that is the one whose rows the screen shows.
    fn plan(&self, shown: &[String]) -> Option<String> {
        let plan = plan_file(self.reader.plan.as_deref()?)?;
        let whole = plain(&plan);
        let (there, rows) = shown.iter().map(|row| plain(row)).filter(|row| !row.is_empty()).fold((0, 0), |(there, rows), row| (there + usize::from(whole.contains(&row)), rows + 1));
        (rows > 0 && there * 4 >= rows * 3).then_some(plan)
    }

    /// A client's answer to the dialog of the card: the numbers of its
    /// choices and words of one's own, or none of both to pass it over.
    pub(super) fn choose(&mut self, asked: &Asks, answer: &J) -> Result<(), String> {
        if self.sent_back(asked, answer) {
            (self.card, self.shown, self.planned) = (None, None, None);
            return Ok(());
        }
        let after = self.alone().and_then(|()| self.go_on(asked, answer));
        self.alone = false;
        self.watch.let_go();
        let after = after.inspect_err(|_| self.refused())?;
        if let Asks::Question(question) = asked {
            self.ended.push((question.title.clone(), None));
        }
        (self.card, self.shown, self.planned) = (None, None, None);
        match after {
            Some(Seen::Next(next)) => self.dialog(next),
            // It gets a card once nothing more is drawn of it.
            Some(Seen::Other) => self.held = Some(Instant::now() + HELD),
            _ => {}
        }
        Ok(())
    }

    /// Has the Terminal's gate shut while the dialog is answered: among its
    /// keys, those a person types there would be sent with the words, or
    /// choose something else. They wait, and go on after. A Core of before
    /// has no gate, and the answer goes in as it did.
    pub(super) fn alone(&mut self) -> Result<(), String> {
        let (pid, until) = (self.told.pid, Instant::now() + TRIES);
        loop {
            match self.watch.shut(|told| told.pid == pid) {
                Wrote::Yes => {
                    self.alone = true;
                    // What was typed right before stands there by then.
                    std::thread::sleep(SEEN);
                    return Ok(());
                }
                Wrote::Older => return Ok(()),
                // The Core is away for a moment, or something else is typed.
                Wrote::Not if Instant::now() < until => std::thread::sleep(AGAIN),
                other => return Ok(other.result()?),
            }
        }
    }

    /// Answers the dialog: what is there after.
    fn go_on(&mut self, asked: &Asks, answer: &J) -> Result<Option<Seen>, String> {
        Ok(match asked {
            Asks::Question(question) => {
                let values = answer.get("answers").and_then(|a| a.get("q1")).map(|v| v.as_arr().iter().filter_map(J::as_str).map(str::to_owned).collect::<Vec<_>>()).unwrap_or_default();
                let after = self.fill(asked, question, &values)?;
                if !self.answered.contains(&question.at) {
                    self.answered.push(question.at);
                }
                // Each was answered from a chat: what is shown before they
                // go asks nothing new.
                match after {
                    Seen::Next(review @ Asks::Review(_)) if self.answered.len() == question.heads.len() => self.press(&review, b"1", Seen::over).ok(),
                    after => Some(after),
                }
            }
            Asks::Plan(plan, _) => Some(self.start(asked, plan, answer)?),
            Asks::Review(_) => {
                let key = answer.str("choice").ok_or(ELSE)?;
                if !matches!(self.seen(asked)?, Seen::Same(_)) {
                    return Err(ELSE.into());
                }
                Some(self.press(asked, key.as_bytes(), Seen::over)?)
            }
        })
    }

    /// Fills in the question on the screen and goes on: what is there after.
    fn fill(&mut self, asked: &Asks, question: &Question, values: &[String]) -> Result<Seen, String> {
        let own = question.choices.len() + 1;
        // A number alone is a word of one's own, as any other.
        let chosen = |value: &String| (1..own).find(|n| *value == choice_id(n - 1));
        let numbers: Vec<usize> = values.iter().filter_map(chosen).collect();
        let words = pasted(values.iter().find(|v| chosen(v).is_none()).map_or("", |w| w.trim()));
        let Seen::Same(Asks::Question(mut now)) = self.seen(asked)? else { return Err(ELSE.into()) };
        // Words typed there are the person's, unless they are these.
        let typed = !now.own.name.is_empty();
        if typed && !written(&now.own.name, &words) {
            return Err(UNSENT.into());
        }
        // In the row for one's own words a digit is a word.
        if now.cursor == Some(own) && !typed {
            now = self.step(asked, b"\x1b[A", |q| q.cursor != Some(own))?;
        }
        if numbers.is_empty() && words.is_empty() {
            if question.heads.is_empty() {
                self.stop(false)?;
                return Ok(Seen::Gone);
            }
            return self.press(asked, b"\x1b[C", Seen::over);
        }
        if !question.many {
            if let Some(number) = numbers.first().filter(|_| words.is_empty()) {
                return self.press(asked, number.to_string().as_bytes(), Seen::over);
            }
            if now.cursor != Some(own) {
                self.step(asked, own.to_string().as_bytes(), |q| q.cursor == Some(own))?;
            }
            if !typed {
                self.type_own(asked, &words)?;
            }
            return self.press(asked, b"\r", Seen::over);
        }
        for (k, choice) in question.choices.iter().enumerate() {
            let on = numbers.contains(&(k + 1));
            if now.choices.get(k).is_some_and(|c| c.on) != on && !choice.name.is_empty() {
                now = self.step(asked, (k + 1).to_string().as_bytes(), |q| q.choices.get(k).is_some_and(|c| c.on) == on)?;
            }
        }
        if !words.is_empty() && !typed {
            while now.cursor != Some(own) {
                let before = now.cursor;
                now = self.step(asked, b"\x1b[B", |q| q.cursor != before)?;
            }
            now = self.type_own(asked, &words)?.ok_or(NOT_TAKEN)?;
        }
        // Down to the row that goes on.
        while now.cursor.is_some() {
            let before = now.cursor;
            now = self.step(asked, b"\x1b[B", |q| q.cursor != before)?;
        }
        self.press(asked, b"\r", Seen::over)
    }

    /// Whether what to change in the plan went by Moonship's mod, with no key
    /// pressed: not where words stand in the dialog that a person typed there,
    /// which would go with it.
    fn sent_back(&mut self, asked: &Asks, answer: &J) -> bool {
        let Asks::Plan(plan, _) = asked else { return false };
        let words = pasted(answer.str("words").unwrap_or_default().trim());
        let no = answer.str("choice") == Some((plan.choices.len() + 1).to_string().as_str());
        let Some(on) = self.planned.clone().filter(|_| no && !words.is_empty() && self.line.can("plan")) else { return false };
        let free = match self.seen(asked) {
            Ok(Seen::Same(Asks::Plan(now, _))) => now.own.name.is_empty(),
            Ok(Seen::Cut(sight)) => sight.is_empty(),
            _ => false,
        };
        if !free || !self.sends_back(&on, &words) {
            return false;
        }
        // It is drawn for a moment still.
        let until = Instant::now() + SHOWS;
        while self.seen(asked).is_ok_and(|seen| !seen.over()) && Instant::now() < until {
            std::thread::sleep(LOOK);
        }
        true
    }

    /// Starts on the plan as the answer says, or tells what to change in it.
    fn start(&mut self, asked: &Asks, plan: &Question, answer: &J) -> Result<Seen, String> {
        let own = plan.choices.len() + 1;
        let number = answer.str("choice").and_then(|c| c.parse::<usize>().ok()).filter(|n| (1..=own).contains(n)).ok_or(ELSE)?;
        let words = pasted(answer.str("words").unwrap_or_default().trim());
        let (now, shown) = match self.seen(asked)? {
            Seen::Same(Asks::Plan(now, shown)) => (now, shown),
            // These words stand there since they were typed and did not go,
            // and are more than the screen shows.
            Seen::Cut(sight) if number == own && sight.is_of(&words) => return self.press(asked, b"\r", Seen::over),
            Seen::Cut(sight) if !sight.is_empty() => return Err(UNSENT.into()),
            _ => return Err(ELSE.into()),
        };
        // Words typed there are the person's, unless they are these.
        let typed = !now.own.name.is_empty();
        if typed && (number < own || !written(&now.own.name, &words)) {
            return Err(UNSENT.into());
        }
        // What was answered is the plan the card came with: where these words
        // leave too little of it in sight, it is the one they were typed under.
        let plan = self.plan(&shown);
        if plan != self.planned && !(typed && plan.is_none()) {
            return Err(ELSE.into());
        }
        if number < own {
            if now.cursor == Some(own) {
                self.step(asked, b"\x1b[A", |q| q.cursor != Some(own))?;
            }
            return self.press(asked, number.to_string().as_bytes(), Seen::over);
        }
        if now.cursor != Some(own) {
            self.step(asked, own.to_string().as_bytes(), |q| q.cursor == Some(own))?;
        }
        if !words.is_empty() && !typed {
            self.type_own(asked, &words)?;
        }
        self.press(asked, b"\r", Seen::over)
    }

    /// Words of one's own, into their row, where the cursor is: pasted, so
    /// that nothing in them acts as a key. What the dialog is then, where the
    /// screen shows all of it: of longer words it shows the end, or in the
    /// full screen the beginning.
    fn type_own(&mut self, asked: &Asks, words: &str) -> Result<Option<Question>, String> {
        let modes = self.screen()?.modes();
        if !modes.bracketed_paste {
            return Err(ELSE.into());
        }
        let there = |seen: &Seen| match seen {
            Seen::Same(now) => now.question().is_some_and(|q| shows(&q.own.name, words, false)),
            Seen::Cut(sight) => sight.is_of(words),
            _ => seen.over(),
        };
        let now = match self.press(asked, &modes.paste(&closed(words)), there)? {
            Seen::Same(now) => now.question().cloned(),
            Seen::Cut(_) => None,
            _ => return Err(ELSE.into()),
        };
        std::thread::sleep(PASTED);
        Ok(now)
    }

    /// A key that leaves the question there, and what it is then.
    fn step(&mut self, asked: &Asks, keys: &[u8], done: impl Fn(&Question) -> bool) -> Result<Question, String> {
        match self.press(asked, keys, |seen| matches!(seen, Seen::Same(now) if now.question().is_some_and(&done)) || seen.over())? {
            Seen::Same(now) => now.question().cloned().ok_or_else(|| ELSE.into()),
            _ => Err(ELSE.into()),
        }
    }

    /// Writes `keys`, and waits until the screen shows what they do. Once
    /// the gate opened by itself, as for a Claude Code that takes long, no
    /// more of the answer goes in: what a person typed may stand there.
    fn press(&mut self, asked: &Asks, keys: &[u8], done: impl Fn(&Seen) -> bool) -> Result<Seen, String> {
        if self.alone {
            let pid = self.told.pid;
            match self.watch.write_alone(keys, |told| told.pid == pid) {
                Wrote::Not => return Err(NOT_TAKEN.into()),
                wrote => wrote.result()?,
            }
        } else {
            self.write(keys)?;
        }
        let until = Instant::now() + SHOWS;
        loop {
            let seen = self.seen(asked)?;
            if done(&seen) {
                return Ok(seen);
            }
            if Instant::now() >= until {
                return Err(NOT_TAKEN.into());
            }
            std::thread::sleep(LOOK);
        }
    }

    /// What the screen shows of the dialog, never half a frame of it.
    fn seen(&self, asked: &Asks) -> Result<Seen, String> {
        let until = Instant::now() + SHOWS / 4;
        let screen = loop {
            let screen = self.screen()?;
            if !screen.modes().synchronized || Instant::now() >= until {
                break screen;
            }
            std::thread::sleep(LOOK);
        };
        Ok(match asks::asks(&screen) {
            Some(now) if now.same(asked) => Seen::Same(now),
            Some(next) => Seen::Next(next),
            None if !asks::stands(&screen) => Seen::Gone,
            None if asks::may_be(&screen, asked) => Seen::Cut(asks::in_sight(&screen)),
            None => Seen::Other,
        })
    }
}

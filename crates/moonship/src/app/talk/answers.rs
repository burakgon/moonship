//! What a person chose and wrote for an agent's question stays with that
//! question for as long as it is asked, whatever its id and however often
//! the agent tells it anew (0.30.2). An agent's program may take a question
//! back for a moment and ask it again: Antigravity's server going and
//! coming back, a step it tells anew, the program that follows it in its
//! Terminal started anew. So a question that is no longer told stays in
//! sight for a moment, and one that comes back with the same words and
//! choices takes up all that was chosen and written for it. One that really
//! went leaves what was written for it in the chat's field, and the field
//! says so: never nowhere. An answer is not given until it was taken: until
//! then its question is kept as it was.

use super::asking::Asking;
use super::listed;
use super::model::Item;
use super::question::Own;
use super::view::Talk;
use crate::chat::js::J;
use std::time::{Duration, Instant};

/// How long a question no longer told stays in sight, taking keys.
pub const LINGER: Duration = Duration::from_secs(3);
/// How many questions that went are kept with their words in the field: one
/// more takes the place of the oldest of these.
const LEFT_MOST: usize = 8;

/// The name of the list they are kept in.
pub(super) const LIST: &str = "asks";

/// Each is one by all it says: two windows may have written under the same.
pub(super) fn same(one: &J, other: &J) -> bool {
    one.text() == other.text()
}
/// What the field says of words it was given from a question that went.
pub const MOVED: &str = "The question went before it was answered: what you wrote for it is in the field.";
/// The same while a waiting message is being changed in it.
const MOVED_LATER: &str = "The question went before it was answered: what you wrote for it is in the field once this change is done.";

/// What a question says that is answered while the agent does not ask it.
pub const LINGERS: &str = "The agent is not asking this right now. Answer once it asks again; what you chose and wrote stays.";
/// What it says once the agent asks it again, which had taken it back as it
/// was answered.
pub const AGAIN: &str = "Your answer did not reach the agent, and it asks again. What you chose and wrote is still here: answer once more.";

/// A question that went: what makes it the same, where the person was in
/// it, and what its words did to the field (the field before and after).
#[derive(Debug)]
pub struct Left {
    print: String,
    asking: Asking,
    moved: Option<(String, String)>,
    /// Read from the disk as the window opened: it goes into the field
    /// should its question not be asked again soon.
    kept: bool,
}

/// How long after a chat is ready a question kept on the disk waits to be
/// asked again before its words go into the field.
const KEPT_WAITS: Duration = Duration::from_secs(3);

/// The words and choices of one question, as kept on the disk.
fn kept_of(print: &str, a: &Asking) -> Option<J> {
    let written = a.own.iter().any(|own| !own.blank()) || a.chosen.iter().any(|c| !c.is_empty());
    written.then(|| {
        let kept = J::obj()
            .with("print", print)
            .with("question", a.question)
            .with("at", a.at)
            .with("chosen", J::Arr(a.chosen.iter().map(|c| J::Arr(c.iter().map(|id| J::from(id.as_str())).collect())).collect()))
            .with("passed", J::Arr(a.passed.iter().map(|passed| J::from(*passed)).collect()))
            .with("own", J::Arr(a.own.iter().map(|own| J::obj().with("on", own.on).with("text", own.words.field.value.as_str())).collect()));
        if a.is_form() { kept.with("fields", a.fields.told()) } else { kept }
    })
}

/// The words of one's own under a question, those of each of its parts; of a
/// form those that are no use to it alone.
pub(super) fn own_words(a: &Asking) -> String {
    let words = if a.is_form() { a.field_texts() } else { a.own.iter().filter(|own| !own.blank()).map(|own| own.words.field.value.trim()).collect() };
    words.join("\n\n")
}

/// What was written under the questions of a chat this window has not
/// opened, as an earlier one kept it.
pub(super) fn kept_under_asks(composer: &super::composer::Composer) -> Vec<String> {
    let kept = composer.asks_path().and_then(|path| listed::read(&path, LIST).ok()).unwrap_or_default();
    kept.iter().filter_map(asking_of).map(|(_, asking)| own_words(&asking)).filter(|words| !words.is_empty() && !holds(composer.text(), words)).collect()
}

/// A question kept on the disk, taken up again.
fn asking_of(kept: &J) -> Option<(String, Asking)> {
    let print = kept.str("print")?.to_owned();
    let own: Vec<Own> = kept
        .arr("own")
        .iter()
        .map(|own| Own { on: own.flag("on"), words: crate::app::multiline::Editor::answer(own.str("text").unwrap_or_default().to_owned()) })
        .collect();
    let chosen: Vec<Vec<String>> = kept.arr("chosen").iter().map(|c| match c { J::Arr(ids) => ids.iter().filter_map(J::as_str).map(str::to_owned).collect(), _ => Vec::new() }).collect();
    let questions = own.len().max(chosen.len());
    if questions == 0 {
        return None;
    }
    let mut chosen = chosen;
    chosen.resize(questions, Vec::new());
    let mut own = own;
    own.resize_with(questions, Own::default);
    let mut passed: Vec<bool> = kept.arr("passed").iter().map(|passed| matches!(passed, J::Bool(true))).collect();
    passed.resize(questions, false);
    let question = (kept.num("question").unwrap_or(0.) as usize).min(questions - 1);
    let at = kept.num("at").unwrap_or(0.) as usize;
    // The row it was left at is lit where that was its answer.
    let pointed = !chosen[question].is_empty() || !own[question].blank();
    let fields = super::fields::Fields::kept(kept.get("fields"), questions);
    Some((print.clone(), Asking { question, at, pointed, looked: pointed.then_some(at), chosen, passed, own, print, fields, ..Asking::default() }))
}

/// What makes a question card the same one: what it asks and offers, not
/// its id. None for a card that is no question. A form is what it takes, also
/// once it was filled in and has the values alone.
pub fn print(ask: &J) -> Option<String> {
    if ask.str("of") != Some("choose") {
        return None;
    }
    if super::fields::has(ask) {
        return Some(J::obj().with("title", ask.str("title").unwrap_or_default()).with("fields", ask.arr("fields").to_vec()).text());
    }
    let questions: Vec<J> = ask
        .arr("questions")
        .iter()
        .map(|q| {
            let choices: Vec<J> = q.arr("choices").iter().map(|c| J::obj().with("id", c.str("id").unwrap_or_default()).with("name", c.str("name").unwrap_or_default())).collect();
            J::obj().with("title", q.str("title").unwrap_or_default()).with("own", q.flag("own")).with("many", q.flag("many")).with("choices", J::Arr(choices))
        })
        .collect();
    Some(J::obj().with("title", ask.str("title").unwrap_or_default()).with("questions", J::Arr(questions)).text())
}

/// Whether the question `a` was answered with the words written for it, as
/// `items` tell: its answer was on its way as the window that kept it closed.
fn answered_since(items: &[Item], a: &Asking) -> bool {
    let said: Vec<&str> = if a.is_form() { a.field_texts() } else { a.own.iter().filter(|own| own.on && !own.blank()).map(|own| own.words.field.value.trim()).collect() };
    let told = |item: &Item| {
        let answers: Vec<&str> = item.j.get("answer").and_then(|answer| answer.get("answers")).map(J::members).unwrap_or_default().iter().flat_map(|(_, given)| given.as_arr()).filter_map(J::as_str).collect();
        said.iter().all(|words| answers.contains(words))
    };
    !said.is_empty() && items.iter().any(|item| item.kind == "ask" && item.str("state") == "answered" && print(&item.j).as_ref() == Some(&a.print) && told(item))
}

impl Asking {
    /// Whether nothing was chosen, written or said for it yet.
    fn untouched(&self) -> bool {
        let empty = if self.is_form() { !self.fields.touched() } else { self.chosen.iter().all(Vec::is_empty) && self.own.iter().all(Own::blank) };
        !self.told && !self.writing && self.hears.is_none() && self.question == 0 && empty
    }

    /// What was chosen and written for the same question as it was asked
    /// before, for each of its questions that has nothing yet; and where the
    /// person was in it, unless they began anew. The words that have no place
    /// beside others written since.
    fn take_back(&mut self, before: Asking) -> Vec<String> {
        if self.untouched() {
            (self.question, self.at, self.pointed, self.looked, self.writing, self.reveal) = (before.question, before.at, before.pointed, before.looked, before.writing, true);
            (self.drawn, self.came) = (false, None);
            self.passed = before.passed;
            // What its server put in stands under what was filled in.
            if self.is_form() {
                (self.chosen, self.own, self.fields) = (before.chosen, before.own, before.fields);
                return vec![];
            }
        } else if self.is_form() {
            let there = self.field_texts();
            return before.field_texts().into_iter().filter(|words| !there.contains(words)).map(str::to_owned).collect();
        }
        let mut rest = Vec::new();
        for ((chosen, own), (now, words)) in before.chosen.into_iter().zip(before.own).zip(self.chosen.iter_mut().zip(&mut self.own)) {
            if now.is_empty() && words.blank() {
                (*now, *words) = (chosen, own);
            } else if words.blank() {
                *words = Own { on: false, ..own };
            } else if !own.blank() && own.words.field.value.trim() != words.words.field.value.trim() {
                rest.push(own.words.field.value.trim().to_owned());
            }
        }
        rest
    }
}

/// Whether the field holds `words` already: their paragraphs, whole and one
/// after another, never as a part of other words ("no" is not in "I don't
/// know").
pub(super) fn holds(field: &str, words: &str) -> bool {
    let paragraphs = |text: &str| text.trim().split("\n\n").map(|paragraph| paragraph.trim().to_owned()).collect::<Vec<_>>();
    let words = paragraphs(words);
    words.iter().any(|paragraph| !paragraph.is_empty()) && paragraphs(field).windows(words.len()).any(|there| there == words)
}

impl Talk {
    /// The question that stays in sight a moment after the agent no longer
    /// told it.
    pub(super) fn lingering_ask(&self) -> Option<&Item> {
        self.lingering.as_ref().filter(|(_, until)| Instant::now() < *until).map(|(item, _)| item)
    }

    /// Whether the chat's program asks `id` now, or tells of a Helper that
    /// does.
    pub(super) fn is_live(&self, id: &str) -> bool {
        let asked = self.conv.state.arr("asks").iter().any(|a| a.as_str() == Some(id)) || self.conv.helper_asks.iter().any(|ask| ask.id == id);
        asked && self.conv.get(id).is_some_and(|item| item.str("state") == "open")
    }

    /// When the question in sight a moment goes, for the window to draw
    /// again then.
    pub fn linger_ends(&self) -> Option<Instant> {
        self.lingering.as_ref().map(|(_, until)| *until).filter(|until| *until > Instant::now())
    }

    /// The card being followed is no longer told: a question nobody
    /// answered stays in sight a moment, as it was, and so does one whose
    /// answer is only on its way.
    pub(super) fn linger(&mut self) {
        let Some(a) = self.asking.as_ref().filter(|a| !a.print.is_empty() && (!a.told || self.is_answering(&a.ask))) else { return };
        let Some(item) = self.shown_ask.as_ref().filter(|item| item.id == a.ask) else { return };
        // One answered, here or in its Terminal, went for good.
        if self.conv.get(&a.ask).is_some_and(|now| now.str("state") == "answered") {
            return;
        }
        self.lingering = Some((item.clone(), Instant::now() + LINGER));
    }

    /// The card asked now is the same question as the one followed: what
    /// was chosen and written for it goes on with it. Else the one followed
    /// went, and is kept with what it left.
    pub(super) fn carry_or_leave(&mut self, over: Asking, now: Option<(&str, Option<&str>)>) -> Option<Asking> {
        // One answered, here or in its Terminal, is never carried nor kept:
        // the same question asked again is asked anew (0.30.2). But until its
        // answer was taken it is not answered here.
        if over.told {
            if self.is_answering(&over.ask) {
                self.answering.push(Asking { hears: None, ..over });
            }
            return None;
        }
        let answered = self.was_answered(&over.ask);
        // Asked on under another id while it stood in sight: as it was.
        if let Some((id, Some(print))) = now
            && !answered
            && !over.print.is_empty()
            && over.print == print
        {
            let said = over.unheard.then(|| AGAIN.to_owned());
            return Some(Asking { ask: id.to_owned(), guarded: false, next: false, said, unheard: false, ..over });
        }
        if answered {
            let _ = self.keep_own(&over);
        } else {
            self.went(over);
        }
        None
    }

    /// The question `over` went before it was answered: its words are in the
    /// field, and all of it is kept should it be asked again. Whether the
    /// field has words of it now.
    fn went(&mut self, over: Asking) -> bool {
        let moved = self.keep_own(&over);
        let has = moved.is_some();
        if !over.print.is_empty() {
            self.left.retain(|left| left.print != over.print);
            if self.left.len() >= LEFT_MOST
                && let Some(oldest) = self.left.iter().position(|left| left.moved.is_some())
            {
                self.left.remove(oldest);
            }
            self.left.push(Left { print: over.print.clone(), asking: Asking { hears: None, ..over }, moved, kept: false });
        }
        has
    }

    /// Whether `ask` was answered, by whomever.
    fn was_answered(&self, ask: &str) -> bool {
        self.conv.get(ask).is_some_and(|item| item.str("state") == "answered")
    }

    /// The answer given here to the question `ask` was not taken, as `why`
    /// says. Its card, where it still stands or is in sight a moment longer,
    /// says so and takes keys again. One whose card went has all that was
    /// chosen and written for it back on the card that asks the same now, or
    /// goes as any question nobody answered; and one that was answered
    /// elsewhere leaves its words in the field.
    pub(super) fn not_answered(&mut self, ask: &str, why: String) {
        let (answered, live) = (self.was_answered(ask), self.is_live(ask));
        if !answered && let Some(a) = self.asking.as_mut().filter(|a| a.ask == ask) {
            (a.said, a.told, a.unheard) = (Some(if live { why } else { LINGERS.to_owned() }), false, true);
            return;
        }
        let over = match self.asking.take_if(|a| a.ask == ask) {
            Some(over) => {
                self.card_hits.clear();
                Some(over)
            }
            None => self.answering.iter().position(|a| a.ask == ask).map(|at| self.answering.remove(at)),
        };
        let Some(over) = over.map(|over| Asking { told: false, said: None, unheard: true, ..over }) else {
            self.composer.warning = Some(why);
            return;
        };
        // Asked again meanwhile.
        if !answered && let Some(now) = self.asking.as_mut().filter(|a| a.print == over.print) {
            let rest = now.take_back(over);
            if !now.told {
                now.said = Some(AGAIN.to_owned());
            }
            if !now.drawn {
                self.card_hits.clear();
            }
            let _ = self.words_to_field(&rest.join("\n\n"));
            return;
        }
        if answered {
            let moved = self.keep_own(&over).is_some();
            let when = if self.composer.editing.is_some() { " once this change is done" } else { "" };
            self.composer.warning = Some(if moved { format!("{why} What you wrote for it is in the field{when}.") } else { why });
        } else if !self.went(over) {
            self.composer.warning = Some(why);
        }
    }

    /// A question asked again that went before: where the person was in
    /// it, and what they wrote, taken back out of the field where it stands
    /// there as it was put.
    pub(super) fn taken_up(&mut self, id: &str, print: &str) -> Option<Asking> {
        let at = self.left.iter().position(|left| left.print == print)?;
        let mut left = self.left.remove(at);
        // One an earlier window kept may have been answered in its Terminal
        // meanwhile: its choice is shown, not chosen, so that what answers
        // it is chosen on what is seen now. Its words stay in its row. A form
        // is answered in no Terminal.
        if left.kept && !left.asking.is_form() {
            left.asking.chosen.iter_mut().for_each(Vec::clear);
        }
        if let Some((before, after)) = &left.moved {
            if self.own_text() == after {
                self.set_own_text(before);
                if self.composer.warning.as_deref().is_some_and(|said| said == MOVED || said == MOVED_LATER) {
                    self.composer.warning = None;
                }
            } else {
                // The field was written on since: the words stay there
                // alone, never in two places to be said twice.
                for own in &mut left.asking.own {
                    *own = Own::default();
                }
                left.asking.writing = false;
            }
        }
        // It went and comes again: as a new card does, it holds keys typed
        // as it comes.
        let (since, guarded, next) = self.coming();
        let said = left.asking.unheard.then(|| AGAIN.to_owned());
        Some(Asking { ask: id.to_owned(), guarded, next, said, unheard: false, told: false, since: Some(since), before: !self.composer.empty(), drawn: false, due: None, folded: false, ..left.asking })
    }

    /// Words of one's own for a question that went, not told: in the
    /// chat's field, after what stands there, and the field says so. What
    /// the field held and holds now, for them to be taken back out.
    pub(super) fn words_to_field(&mut self, words: &str) -> Option<(String, String)> {
        let put = self.words_after(words)?;
        self.composer.say(if self.composer.editing.is_some() { MOVED_LATER } else { MOVED }.to_owned());
        Some(put)
    }

    /// The same, with nothing said of it.
    pub(super) fn words_after(&mut self, words: &str) -> Option<(String, String)> {
        let words = words.trim();
        // Never twice: words the field holds already (put there before a
        // window ended) are not added again.
        if words.is_empty() || holds(self.own_text(), words) {
            return None;
        }
        let before = self.own_text().to_owned();
        let after = if before.trim().is_empty() { words.to_owned() } else { format!("{}\n\n{words}", before.trim_end()) };
        self.set_own_text(&after);
        Some((before, after))
    }

    /// The field's own words. While a waiting message is being changed in it
    /// they are what it holds again after that: nothing put there meanwhile
    /// goes with that message.
    fn own_text(&self) -> &str {
        self.composer.editing.as_ref().map_or(self.composer.text(), |editing| editing.before.str("text").unwrap_or_default())
    }

    fn set_own_text(&mut self, text: &str) {
        match &mut self.composer.editing {
            Some(editing) => editing.before.set("text", text),
            None => self.composer.set(text),
        }
        self.composer.keep();
    }

    /// What was written under questions whose answer nobody took yet, each
    /// question's words together; not what the field holds already.
    pub(super) fn written_under_asks(&self) -> Vec<String> {
        let now = self.asking.iter().filter(|a| !a.told || self.is_answering(&a.ask));
        let left = self.left.iter().filter(|left| left.moved.is_none()).map(|left| &left.asking);
        now.chain(&self.aside).chain(&self.answering).chain(left).map(own_words).filter(|words| !words.is_empty() && !holds(self.own_text(), words)).collect()
    }

    /// Lets go of what was written under its questions: it is put aside.
    pub(super) fn forget_asks(&mut self) {
        (self.asking, self.lingering) = (None, None);
        self.aside.clear();
        self.answering.clear();
        self.left.clear();
        self.card_hits.clear();
        self.keep_asks();
    }

    /// Lets go of the chat: what was written for its questions is in its
    /// field, kept on the disk, and the questions with it, for the chat of
    /// the same Terminal made next.
    pub(super) fn let_go_of_asks(&mut self) -> Vec<Left> {
        self.lingering = None;
        if let Some(over) = self.asking.take() {
            let _ = self.carry_or_leave(over, None);
        }
        for over in std::mem::take(&mut self.aside) {
            self.went(over);
        }
        // Nobody will hear whether these were taken.
        for over in std::mem::take(&mut self.answering) {
            self.went(Asking { told: false, ..over });
        }
        std::mem::take(&mut self.left)
    }

    /// Keeps what was chosen and written for its questions beside the
    /// draft, where it changed: a window that opens next takes it up.
    pub(super) fn keep_asks(&mut self) {
        // One answered here too, until its answer was taken.
        let now = self.asking.as_ref().filter(|a| !a.told || self.is_answering(&a.ask));
        let mut all: Vec<J> = now.into_iter().chain(&self.aside).chain(&self.answering).filter_map(|a| kept_of(&a.print, a)).collect();
        // One whose words went into the field is kept there alone.
        all.extend(self.left.iter().filter(|left| left.moved.is_none()).filter_map(|left| kept_of(&left.print, &left.asking)));
        if all == self.composer.asks_kept {
            return;
        }
        // It may have left for the field just now: it stays here too until that
        // is on the disk.
        let mut stays = self.composer.asks_kept.clone();
        stays.retain(|kept| all.iter().all(|one| one.str("print") != kept.str("print")));
        if !stays.is_empty() && !self.composer.is_sure() {
            all.splice(0..0, stays);
        }
        match self.composer.keep_asks(all) {
            Ok(()) => self.composer.asks_unkept = false,
            Err(why) if !std::mem::replace(&mut self.composer.asks_unkept, true) => {
                self.composer.say(format!("What you wrote for the agent's question could not be kept on this computer's disk ({why}): it is on its card while the window is open."));
            }
            Err(_) => {}
        }
    }

    /// Takes up what an earlier window kept of its questions. Where it cannot be
    /// read it stays, and is looked for again.
    pub(super) fn read_kept_asks(&mut self) {
        let Some(path) = self.composer.asks_path() else { return };
        let rows = match listed::read(&path, LIST) {
            Ok(rows) => rows,
            Err(why) => return self.composer.stays_unread(&why),
        };
        for row in rows {
            if !self.composer.asks_kept.iter().any(|kept| same(kept, &row))
                && let Some((print, asking)) = asking_of(&row)
            {
                self.left.push(Left { print, asking, moved: None, kept: true });
                self.composer.asks_kept.push(row);
                self.kept_since = None;
            }
        }
    }

    /// Looks again for what an earlier window kept beside the draft, where that
    /// could not be read. When to look next.
    pub(super) fn read_again(&mut self) -> Option<Duration> {
        let at = self.composer.unread?;
        let now = Instant::now();
        if now >= at {
            self.composer.unread = None;
            self.composer.read_sent();
            self.read_kept_asks();
        }
        self.composer.unread.map(|at| at.saturating_duration_since(now))
    }

    /// Questions kept on the disk that were not asked again once the chat
    /// was ready for a moment: their words go into the field, as the field
    /// says. Whether any is still waiting.
    pub(super) fn settle_kept_asks(&mut self) -> bool {
        if !self.left.iter().any(|left| left.kept) {
            return false;
        }
        if !self.conv.ready {
            return true;
        }
        let since = *self.kept_since.get_or_insert_with(Instant::now);
        if since.elapsed() < KEPT_WAITS {
            return true;
        }
        let gone: Vec<Left> = {
            // What was written for a Helper waits for its card, which a
            // person has not asked for yet.
            let left = std::mem::take(&mut self.left);
            let (gone, stay) = left.into_iter().partition(|left| left.kept && !self.helper_asks(&left.print));
            self.left = stay;
            gone
        };
        for left in gone {
            if !answered_since(&self.conv.items, &left.asking) {
                let _ = self.keep_own(&left.asking);
            }
        }
        false
    }

    /// Takes up the questions a chat of the same Terminal left: each as that
    /// one had it. Words it put in its field, where that could not be kept, are
    /// not in this one.
    pub(super) fn take_left(&mut self, left: Vec<Left>) {
        for mut left in left {
            let words = own_words(&left.asking);
            if left.moved.is_some() && !words.is_empty() && !holds(self.own_text(), &words) {
                (left.moved, left.kept) = (None, true);
            }
            self.left.retain(|one| one.print != left.print);
            self.left.push(left);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An answer that was on its way as the window closed, and was taken: what
    /// was kept of it is not put in the field a second time.
    #[test]
    fn an_answer_taken_after_its_window_closed_is_not_said_again() {
        let ask = |state: &str, answer: &str| {
            let questions = r#"[{"id":"q1","title":"Colour?","own":true,"choices":[{"id":"red","name":"Red"}]}]"#;
            Item::of(J::parse(&format!(r#"{{"id":"a","kind":"ask","of":"choose","title":"Colours?","state":"{state}","questions":{questions}{answer}}}"#)).unwrap(), 1).unwrap()
        };
        let print = print(&ask("open", "").j).unwrap();
        let kept = |text: &str, on: bool| Asking { own: vec![Own { on, words: crate::app::multiline::Editor::answer(text.into()) }], chosen: vec![vec![]], print: print.clone(), ..Asking::default() };
        let taken = ask("answered", r#","answer":{"by":"studio","answers":{"q1":["a little of both"]}}"#);
        assert!(answered_since(&[taken], &kept("a little of both ", true)));
        for (item, own) in [
            (ask("open", ""), kept("a little of both", true)),
            (ask("gone", ""), kept("a little of both", true)),
            (ask("answered", r#","answer":{"by":"phone","answers":{"q1":["red"]}}"#), kept("a little of both", true)),
            (ask("answered", r#","answer":{"by":"studio","answers":{"q1":["a little of both"]}}"#), kept("a little of both", false)),
        ] {
            assert!(!answered_since(&[item], &own));
        }
    }

    /// What a window kept of an answer to a Helper is no message while that
    /// still asks: it waits for its card, and is in the field once nobody asks
    /// it.
    #[cfg(target_os = "linux")]
    #[test]
    fn words_kept_for_a_helper_wait_for_its_card() {
        use super::super::asking::tests::heard::{chat, hears};
        let told = |ask: &str| format!(r#"{{"state":{{"helpers":[{{"id":"r6","terminal":"6","name":"Survey"{ask}}}]}}}}"#);
        let mut talk = chat();
        hears(&mut talk, &[told(r#","says":"Which colour?","ask":"r6""#)]);
        let print = print(&talk.conv.helper_asks[0].j).unwrap();
        let own = vec![Own { on: true, words: crate::app::multiline::Editor::answer("Blue".into()) }];
        talk.left.push(Left { print: print.clone(), asking: Asking { own, chosen: vec![vec![]], passed: vec![false], print, ..Asking::default() }, moved: None, kept: true });
        talk.kept_since = Instant::now().checked_sub(KEPT_WAITS);
        assert!(!talk.settle_kept_asks() && talk.composer.empty());
        talk.show_helper("r6".into());
        assert_eq!(talk.asking.as_ref().unwrap().own[0].words.field.value, "Blue");
        assert!(talk.put_helper_away());
        hears(&mut talk, &[told("")]);
        talk.follow_ask();
        assert_eq!((talk.composer.text(), talk.composer.warning.as_deref()), ("Blue", Some(MOVED)));
    }

    /// A form is kept with what was filled in and which of its fields were in
    /// sight, by what it takes: told again once it was filled in it is the
    /// same, so that its words are not said a second time; and only those that
    /// are of use elsewhere go to the field at all.
    #[test]
    fn a_form_is_kept_with_its_fields_and_known_again() {
        let ask = |state: &str, answer: &str| {
            let fields = r#"[{"id":"name","name":"Name","type":"text"},{"id":"count","name":"Count","type":"whole","value":3},{"id":"on","name":"Shown","type":"yes","value":true}]"#;
            Item::of(J::parse(&format!(r#"{{"id":"a","kind":"ask","of":"form","title":"What is it?","server":"notes","state":"{state}","fields":{fields}{answer}}}"#)).unwrap(), 1).unwrap()
        };
        let open = ask("open", "").j;
        let mut a = Asking { chosen: vec![vec![]; 3], own: (0..3).map(|_| Own::default()).collect(), print: print(&open).unwrap(), ..Asking::default() };
        a.takes_form(&open);
        a.own[0] = Own { on: true, words: crate::app::multiline::Editor::answer("Orbit 2".into()) };
        a.fills();
        let (print, again) = asking_of(&kept_of(&a.print, &a).unwrap()).unwrap();
        assert_eq!((print.as_str(), own_words(&again).as_str(), again.chosen[2].join(",").as_str()), (a.print.as_str(), "Orbit 2", "yes"));
        assert_eq!((again.field_done(0), again.field_done(1)), (Some(true), Some(false)));
        assert!(answered_since(&[ask("answered", r#","answer":{"by":"here","form":{"name":"Orbit 2","count":3,"on":true}}"#)], &again));
        assert!(!answered_since(&[ask("answered", r#","answer":{"by":"here","form":{"name":"Orbit","count":3}}"#)], &again));
        // A question of an agent's keeps nothing of the kind.
        assert!(kept_of("p", &Asking { chosen: vec![vec!["red".into()]], own: vec![Own::default()], ..Asking::default() }).unwrap().get("fields").is_none());
    }

    /// Words are in the field only as a paragraph of their own: a short
    /// answer inside other words is not, and is never dropped for it.
    #[test]
    fn the_field_holds_words_only_as_a_whole_paragraph() {
        assert!(!holds("I don't know", "no"));
        assert!(!holds("look", "ok"));
        assert!(holds("I don't know\n\nno", "no"));
        assert!(holds("  no  ", " no"));
        assert!(holds("first thought\n\nWater, cold\nwith lemon", "Water, cold\nwith lemon"));
        assert!(!holds("", ""));
    }
}

/// What the next window finds of what was written under questions.
#[cfg(all(test, target_os = "linux"))]
mod reopened {
    use super::super::asking::tests::heard::chat;
    use super::super::composer::Composer;
    use super::*;

    struct Folder(std::path::PathBuf);

    impl Folder {
        fn new(of: &str) -> Folder {
            Folder(std::env::temp_dir().join(format!("ms-asks-{of}-{}", std::process::id())))
        }

        fn window(&self) -> Talk {
            let mut talk = chat();
            talk.composer = Composer::kept_in(&self.0, "ab12");
            talk.conv.ready = true;
            talk.read_kept_asks();
            talk
        }

        fn rows(&self) -> usize {
            listed::read(&self.0.join("ab12.asks.json"), LIST).unwrap().len()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn under(n: usize, words: &str) -> Asking {
        let own = vec![Own { on: true, words: crate::app::multiline::Editor::answer(words.into()) }];
        Asking { ask: format!("a{n}"), print: format!("question {n}"), own, chosen: vec![vec![]], passed: vec![false], ..Asking::default() }
    }

    /// As many as are written are read, and none goes for another.
    #[test]
    fn nine_pending_answers_reopen_as_nine() {
        let folder = Folder::new("nine");
        let mut first = folder.window();
        (1..=9).for_each(|n| first.put_card_aside(under(n, &format!("reply {n}"))));
        first.keep_asks();
        assert_eq!(folder.rows(), 9);
        drop(first);
        let mut next = folder.window();
        let recovered = next.written_under_asks();
        next.keep_asks();
        assert_eq!((recovered.len(), folder.rows()), (9, 9), "{recovered:?}");
        // Nor does one go whose words are nowhere else, as its question went.
        next.left.iter_mut().for_each(|left| left.asking.own[0].words.field.value.clear());
        next.left.iter_mut().for_each(|left| left.asking.chosen = vec![vec!["red".into()]]);
        next.went(under(10, ""));
        next.keep_asks();
        assert_eq!(folder.rows(), 9);
    }

    #[test]
    fn an_unfinished_answer_stays_until_the_field_that_has_it_is_kept() {
        let folder = Folder::new("moved");
        let mut first = folder.window();
        first.put_card_aside(under(1, "Unfinished"));
        first.keep_asks();
        drop(first);
        let moves = |folder: &Folder| {
            let mut next = folder.window();
            assert_eq!(next.written_under_asks(), ["Unfinished"]);
            next.kept_since = Instant::now().checked_sub(KEPT_WAITS);
            next.settle_kept_asks();
            next.keep_asks();
            assert_eq!(next.composer.text(), "Unfinished");
            next
        };
        // The disk takes the draft not at all, and lets the cards' file go.
        std::fs::create_dir_all(folder.0.join("ab12.partial")).unwrap();
        let next = moves(&folder);
        assert!(next.composer.warning.as_deref().is_some_and(|said| said.contains("could not be kept") && said.ends_with(MOVED)));
        drop(next);
        assert_eq!((folder.window().composer.text(), folder.rows()), ("", 1));
        let mut last = moves(&folder);
        std::fs::remove_dir(folder.0.join("ab12.partial")).unwrap();
        // It is tried again after a while, and is then in the field alone.
        last.keep_asks();
        assert_eq!(folder.rows(), 1);
        last.composer.tried = None;
        last.keep_asks();
        assert_eq!((folder.rows(), folder.window().composer.text()), (0, "Unfinished"));
    }

    /// The chat of the same Terminal made next has a field of its own: what the
    /// one before could not keep there is not taken for kept.
    #[test]
    fn what_went_into_a_field_that_was_not_kept_goes_to_the_next_chat() {
        let folder = Folder::new("made-anew");
        let mut first = folder.window();
        std::fs::create_dir_all(folder.0.join("ab12.partial")).unwrap();
        first.put_card_aside(under(1, "Unfinished"));
        first.keep_asks();
        let left = first.let_go_of_asks();
        assert_eq!(first.composer.text(), "Unfinished");
        drop(first);
        std::fs::remove_dir(folder.0.join("ab12.partial")).unwrap();
        let mut next = folder.window();
        next.take_left(left);
        next.keep_asks();
        assert_eq!((next.composer.text(), next.written_under_asks().len(), folder.rows()), ("", 1, 1));
        next.kept_since = Instant::now().checked_sub(KEPT_WAITS);
        next.settle_kept_asks();
        next.keep_asks();
        assert_eq!((next.composer.text(), folder.rows()), ("Unfinished", 0));
    }
}

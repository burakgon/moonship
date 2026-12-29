//! A message goes into Claude Code's prompt by Moonship's mod, where that is
//! there: its words stand there at once and whole, as if they had been typed.
//! A long one that is pasted Claude is told was pasted, and takes for what the
//! person was given rather than for what they say; these are their own words,
//! however long. Return is a key as ever, once the screen shows them in front.
//!
//! What the person has begun there goes aside with Claude Code's own key, which
//! brings it back by itself. Where it cannot, as something is put aside already
//! or the screen does not tell whose words those are, the mod tells what stands
//! there, and that goes back the way the message went in, before anybody types.
//! Files, a command, whose list opens as it is typed, and what is pasted in the
//! prompt already need the keys.
use super::left::marked;
use super::*;

/// How long the mod may take to write them, and how much longer its answer is
/// waited for: less, both, than nobody may type.
const WRITES: Duration = Duration::from_millis(900);
const LATE: Duration = Duration::from_millis(300);
/// How often it is asked for one message: other words may stand there than it
/// was told of.
const TRIES: u32 = 3;
/// How often it is tried to bring back what stood in the prompt, where that is
/// not in front.
const AGAIN: Duration = Duration::from_secs(1);

/// How the words of a message go in by the mod.
#[derive(Debug, Default)]
pub(super) struct Fill {
    /// The number it was asked with, until it answers, and how often it was.
    asked: Option<u64>,
    times: u32,
    /// What stood in the prompt in their place.
    draft: String,
    /// They stand there, or went from there.
    pub(super) done: bool,
}

/// What stood in the prompt and could not go back there yet: the number the mod
/// was asked with for it, and when it is asked again.
#[derive(Debug, Default)]
pub(super) struct Back {
    words: String,
    asked: Option<u64>,
    at: Option<Instant>,
}

/// Whether words go in as they are: none that Claude Code takes for a command,
/// or answers with a list of files, as they are typed.
fn plain(words: &str) -> bool {
    let last = words.split_whitespace().next_back().unwrap_or_default();
    !words.trim_start().starts_with(['/', '!', '#']) && !last.starts_with('@')
}

impl Follow {
    /// Asks the mod to write `words` in the prompt where `was` stands, and
    /// nothing else: the number its answer has.
    fn writes(&mut self, words: &str, was: &str) -> Option<u64> {
        let what = J::obj().with("do", "type").with("words", words).with("was", was);
        self.line.can("type").then(|| self.line.ask(what, WRITES)).flatten()
    }

    /// Has the mod write the message being typed into the prompt, as that is
    /// `shown`: false where it is to be pasted.
    pub(super) fn fills(&mut self, shown: &prompt::Prompt, now: Instant) -> bool {
        let out = &self.out[0];
        // The `!` of a line for the shell is no part of its words: these would
        // be run.
        let aside = !shown.draft.is_empty() && shown.sure && !shown.stashed || shown.draft.starts_with('!');
        !aside && out.fill.times == 0 && out.files.is_empty() && plain(&out.words) && self.asks_to_fill("", now)
    }

    fn asks_to_fill(&mut self, was: &str, now: Instant) -> bool {
        let words = self.out[0].words.clone();
        let asked = self.writes(&words, was);
        if asked.is_some() {
            let out = &mut self.out[0];
            out.fill = Fill { asked, times: out.fill.times + 1, draft: was.to_owned(), done: false };
            (out.step, out.until, out.at) = (Step::Fills, now + WRITES + LATE, now + WRITES + LATE);
        }
        asked.is_some()
    }

    /// The mod did not say in time that it wrote them. Where it did after all
    /// the screen shows it; else they are pasted.
    pub(super) fn fills_late(&mut self, now: Instant) {
        self.watch.let_go();
        let out = &mut self.out[0];
        (out.fill.asked, out.step, out.at) = (None, Step::Waits, now);
    }

    /// The gate is shut again for a message the mod was asked to write: whether
    /// it stands in the prompt that `screen` shows, or went from there.
    pub(super) fn was_filled(&mut self, screen: &vt::Screen, now: Instant) -> bool {
        let out = &mut self.out[0];
        if out.fill.times == 0 {
            return false;
        }
        if prompt::holds(screen, &out.words) {
            self.stands_there(now);
        } else if out.fill.done && prompt::prompt(screen).is_some() {
            // Somebody sent it there, or took it away.
            let id = out.id.clone();
            out.step = Step::Lands;
            self.unsure(id);
            self.next_out(now);
        } else {
            return false;
        }
        true
    }

    /// The words of the message being typed stand in the prompt: Return is a
    /// step of its own, once the chat has kept that it goes.
    fn stands_there(&mut self, now: Instant) {
        let out = &mut self.out[0];
        let first = !std::mem::replace(&mut out.fill.done, true);
        (out.step, out.at, out.until, out.behind) = (Step::Pastes, now, now + SHOWS, None);
        if first {
            self.events.push(Event::Goes(out.id.clone()));
        }
    }

    /// What the mod said to what it was asked with number `n`: whether that was
    /// about the words of a message, or about what stood there before it.
    pub(super) fn filled(&mut self, n: u64, said: &Result<J, String>, now: Instant) -> bool {
        let written = said.as_ref().is_ok_and(|said| said.flag("typed"));
        let there = said.as_ref().ok().and_then(|said| said.str("text")).filter(|there| !marked(there)).map(str::to_owned);
        if self.back.asked.take_if(|asked| *asked == n).is_some() {
            match there {
                // It had written them, and could not say so.
                there if written || there.as_ref().is_some_and(|there| there.starts_with(&self.back.words)) => self.back = Back::default(),
                Some(there) if !there.is_empty() => self.brings_back(&there, now),
                _ => {}
            }
            return true;
        }
        let Some(out) = self.out.front_mut().filter(|out| out.fill.asked == Some(n)) else { return false };
        out.fill.asked = None;
        if out.step == Step::Returns {
            if written {
                out.fill.draft.clear();
            }
            self.goes_back(&there.unwrap_or_default(), now);
        } else if written {
            self.stands_there(now);
        } else {
            let other = there.filter(|there| *there != out.fill.draft && out.fill.times < TRIES);
            out.fill.draft.clear();
            if !other.is_some_and(|other| self.asks_to_fill(&other, now)) {
                // As without the mod, over what stands there.
                let out = &mut self.out[0];
                (out.step, out.at, out.until) = (Step::Looks, now, now + SHOWS);
            }
        }
        true
    }

    /// The message being typed leaves: what stood in the prompt before it goes
    /// back there first, in its place where it was not sent. Whether that is on
    /// its way.
    pub(super) fn gives_back(&mut self, now: Instant) -> bool {
        let Some(out) = self.out.front().filter(|out| out.fill.done && out.step != Step::Returns) else { return false };
        let sent = out.step == Step::Lands;
        if sent && out.fill.draft.is_empty() {
            return false;
        }
        let (draft, was) = (out.fill.draft.clone(), if sent { String::new() } else { out.words.clone() });
        let asked = self.writes(&draft, &was);
        let out = &mut self.out[0];
        (out.fill.asked, out.step) = (asked, Step::Returns);
        // At once, where nobody is there to ask.
        out.at = if asked.is_some() { now + WRITES + LATE } else { now };
        true
    }

    /// The message being typed left, and `there` is what stands in the prompt:
    /// what did not go back there yet does later. The next is typed.
    pub(super) fn goes_back(&mut self, there: &str, now: Instant) {
        let draft = self.out.front_mut().map(|out| std::mem::take(&mut out.fill.draft)).unwrap_or_default();
        if !draft.is_empty() {
            self.back = Back { words: draft, asked: None, at: Some(now + AGAIN) };
            if !there.is_empty() {
                self.brings_back(there, now);
            }
        }
        self.next_out(now);
    }

    /// Asks the mod to bring back what stood in the prompt, before what stands
    /// `there` by now.
    fn brings_back(&mut self, there: &str, now: Instant) {
        let words = if there.is_empty() { self.back.words.clone() } else { format!("{}\n{there}", self.back.words) };
        self.back.asked = self.writes(&words, there);
        self.back.at = Some(now + AGAIN);
    }

    /// The program ends, and the same conversation opens again: what stood in
    /// its prompt, as far as the mod told that whole, goes back into the new
    /// one.
    pub(super) fn keeps_draft(&mut self) {
        let under = self.out.front_mut().map(|out| std::mem::take(&mut out.fill.draft)).unwrap_or_default();
        let stood = [std::mem::take(&mut self.back.words), under, self.left.whole().to_owned()];
        let words = stood.into_iter().filter(|words| !words.is_empty()).collect::<Vec<_>>().join("\n");
        self.back = if words.is_empty() { Back::default() } else { Back { words, asked: None, at: Some(Instant::now() + AGAIN) } };
    }

    /// Once more, where it could not go back yet: not while a message or a
    /// choice goes through the prompt.
    pub(super) fn back_again(&mut self, now: Instant) {
        if self.back.at.is_some_and(|at| now >= at) {
            self.back.at = Some(now + AGAIN);
            if self.out.is_empty() && !self.chosen.busy() && self.going.is_none() {
                self.brings_back("", now);
            }
        }
    }

    pub(super) fn back_at(&self) -> Option<Instant> {
        self.back.at
    }

    /// Nobody waits for the prompt any more: the last word to the mod is what
    /// stood there.
    pub(super) fn nobody_waits(&mut self) {
        let back = std::mem::take(&mut self.back);
        if !back.words.is_empty() && back.asked.is_none() {
            self.writes(&back.words, "");
        }
        let Some(out) = self.out.front_mut() else { return };
        let Fill { draft, done, asked, .. } = std::mem::take(&mut out.fill);
        let was = if matches!(out.step, Step::Lands | Step::Returns) { String::new() } else { out.words.clone() };
        if done && asked.is_none() && !draft.is_empty() {
            self.writes(&draft, &was);
        }
    }

    /// Message `id` with `words` left the prompt. Of a command of Claude Code's
    /// own nobody tells more.
    pub(super) fn left_the_prompt(&mut self, id: String, words: &str, now: Instant) {
        let first = words.split_whitespace().next().unwrap_or_default();
        if !first.strip_prefix('/').is_some_and(|name| !name.contains('/')) {
            self.unheard.push((id, now));
        }
    }

    /// Messages that left the prompt, and that Claude Code neither wrote down
    /// nor told of though it rests: what became of them is not known.
    pub(super) fn never_heard(&mut self, now: Instant) {
        let waits = self.told.works() || self.reader.running() || self.reader.ahead() || self.path.is_none();
        // A hook of the person's may hold one for a while.
        let most = self.lands / 2;
        let mut lost = Vec::new();
        self.unheard.retain_mut(|(id, since)| {
            if self.reader.has(id) {
                return false;
            }
            if waits {
                *since = now;
            }
            let late = now.saturating_duration_since(*since) >= most;
            lost.extend(late.then(|| std::mem::take(id)));
            !late
        });
        for id in lost {
            self.unsure(id);
        }
    }
}

impl Out {
    /// Whether the prompt that `screen` shows has this message. One that is
    /// higher than there is room for, as in a Terminal on a phone, is known
    /// by its end.
    pub(super) fn stands(&self, screen: &vt::Screen) -> bool {
        (self.fill.done || prompt::is_cut(screen)) && prompt::holds(screen, &self.words) || prompt::prompt(screen).is_some_and(|prompt| self.shown(&prompt.draft))
    }
}

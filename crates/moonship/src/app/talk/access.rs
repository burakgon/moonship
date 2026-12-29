//! One control for what an agent may do, in the same words for every
//! agent: Ask Before Edits, Accept Edits, Auto, Full Access, those the agent has,
//! each with a line of what it means for that agent; and under them in its
//! menu Plan First, ticked while it holds, for an agent that plans. Both
//! are the agent's own modes, as its chat's program names them.

use super::composer::Press;
use super::text;
use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    renderer::Align,
    sidebar::Rect,
    theme::Theme,
};
use crate::chat::js::J;

/// Moonship's words, in their order, by what the program calls them.
pub const WORDS: [(&str, &str); 4] = [("ask", "Ask Before Edits"), ("edits", "Accept Edits"), ("auto", "Auto"), ("full", "Full Access")];

/// A word of what an agent may do unasked, as a person reads it: also of the
/// two that are no choice of the control.
pub fn called(access: &str) -> &str {
    let others = [("plan", "Plan First"), ("dontAsk", "Don’t Ask")];
    WORDS.iter().chain(&others).find(|(word, _)| *word == access).map_or(access, |(_, name)| name)
}

/// What a Helper may do with the next message, in the words that stand
/// over one it was sent: it answers, or it may edit too.
const HELPER: [(&str, &str); 2] = [("ask", "Ask"), ("edits", "Edits allowed")];

/// What the agent may do as its chat tells it now.
#[derive(Debug, Clone, PartialEq)]
pub struct Access {
    /// The option they are chosen by.
    pub option: String,
    /// Each choice: its id, Moonship's word for it, what it means for
    /// this agent.
    pub choices: Vec<(String, &'static str, &'static str, String)>,
    /// Those of them that cannot be taken now, each with why.
    pub not: Vec<(String, String)>,
    /// The one in force: its kind ("ask"…), none where the agent's own mode
    /// is none of them; and while it plans, the one it goes back to.
    pub current: Option<&'static str>,
    pub shown: String,
    /// Planning first: the choice that is, whether it is on, and what
    /// turning it off chooses.
    pub plan: Option<(String, bool, String)>,
    /// What planning first means for this agent, as its program says it.
    pub plan_about: String,
    pub locked: bool,
    /// What the chats of its profile begin with, by its word, and how that
    /// profile is called: where its program tells it (0.54).
    pub begins: Option<(String, String)>,
}

/// The key of a menu's row that cannot be chosen now, and is drawn so.
pub const NOT: &str = "@not";

/// Whether none of an option's choices can be taken now: they are chosen
/// elsewhere, or not yet, for the `why` it has.
pub fn shut(option: &J) -> bool {
    option.flag("locked") || option.str("why").is_some()
}

/// Whether it does everything unasked, as its chat's program sees that too.
pub use crate::chat::is_full;

/// What the chip says of planning first while it holds, after the one it
/// goes back to, as the phones say it.
const PLANNING: &str = " · Plan First";

/// A mode as a person reads it everywhere, whatever the agent's own
/// program calls it (0.30): "Ask before edits" is "Ask Before Edits", as
/// "Plan first" is "Plan First"; a name of another kind stays its own.
pub fn named(name: &str) -> String {
    WORDS.iter().map(|(_, word)| *word).chain(["Plan First"]).find(|word| word.eq_ignore_ascii_case(name.trim())).map_or_else(|| name.to_owned(), str::to_owned)
}

/// The words of a chat's kind, a Helper's or any other's.
fn words(state: &J) -> &'static [(&'static str, &'static str)] {
    if state.flag("helper") { &HELPER } else { &WORDS }
}

impl Access {
    /// From a chat's state; none where its program names no mode in these
    /// words (one before 0.29 shows its own chip).
    pub fn of(state: &J) -> Option<Access> {
        let options = state.arr("options");
        let mode = options.iter().find(|o| o.str("id") == Some("mode"))?;
        let words = words(state);
        let word = |kind: &str| words.iter().find(|(k, _)| *k == kind).copied();
        let mut choices: Vec<(String, &'static str, &'static str, String)> = mode
            .arr("choices")
            .iter()
            .filter_map(|c| {
                let (kind, name) = word(c.str("access")?)?;
                Some((c.str("id")?.to_owned(), kind, name, c.str("about").unwrap_or_default().to_owned()))
            })
            .collect();
        choices.sort_by_key(|(_, kind, _, _)| words.iter().position(|(k, _)| k == kind));
        let not = mode.arr("choices").iter().filter_map(|c| Some((c.str("id")?.to_owned(), c.str("why")?.to_owned()))).collect();
        let plan = mode.arr("choices").iter().find(|c| c.flag("plan"));
        if choices.is_empty() && plan.is_none() {
            return None;
        }
        let value = mode.str("value").unwrap_or_default();
        let planning = plan.is_some_and(|p| p.str("id") == Some(value));
        // While it plans, the one it goes back to after: where the program
        // does not say, the first, as the agents go back to asking.
        let first = choices.first().map_or("", |c| c.0.as_str());
        let held = if planning { mode.str("before").filter(|b| !b.is_empty()).unwrap_or(first) } else { value };
        let current = choices.iter().find(|(id, ..)| id == held).map(|(_, kind, ..)| *kind);
        let shown = match current.and_then(word) {
            Some((_, name)) => name.to_owned(),
            None if planning => mode.arr("choices").iter().find(|c| c.str("id") == Some(held)).and_then(|c| c.str("name")).unwrap_or_default().to_owned(),
            None => mode.str("shown").unwrap_or_default().to_owned(),
        };
        let back = if held.is_empty() || held == value { choices.first().map(|c| c.0.clone()).unwrap_or_else(|| "default".into()) } else { held.to_owned() };
        Some(Access {
            option: "mode".into(),
            choices,
            not,
            current,
            shown,
            plan: plan.and_then(|p| Some((p.str("id")?.to_owned(), planning, back.clone()))),
            plan_about: plan.and_then(|p| p.str("about")).unwrap_or_default().to_owned(),
            locked: shut(mode),
            begins: mode.get("begins").and_then(|begins| Some((begins.str("access")?.to_owned(), begins.str("of")?.to_owned()))),
        })
    }

    /// Whether it plans first now.
    pub fn planning(&self) -> bool {
        self.plan.as_ref().is_some_and(|(_, on, _)| *on)
    }

    /// What its chip says: the one in force, and planning first while it
    /// holds.
    pub fn said(&self) -> String {
        if self.planning() { format!("{}{PLANNING}", self.shown) } else { self.shown.clone() }
    }

    /// Whether it has a chip: choices to make, or planning to turn on.
    fn chipped(&self) -> bool {
        !self.choices.is_empty() || self.plan.is_some()
    }

    /// How wide its chip is, in points, with the room after it.
    pub fn width(&self, narrow: bool) -> f64 {
        if !self.chipped() {
            return 0.;
        }
        (if narrow { 8. + 9. + 8. + 10. + 8. } else { 8. + 9. + 7. + text::wide(Style::Quiet, &self.said()) + if self.locked { 0. } else { 7. + 10. } + 8. }) + 4.
    }

    /// Draws the chip from `chip`'s start; where it is.
    pub fn paint(&self, p: &mut Paint<'_, '_>, t: &Theme, chip: Rect, narrow: bool, hover: Option<&Press>) -> Rect {
        let scale = p.scale;
        let px = |v: f64| (v * scale).round() as i32;
        let c = &t.chrome;
        let x = chip.x;
        let mut r = Rect { width: 0, ..chip };
        if self.chipped() {
            let said = self.said();
            let wide = if narrow { 8. + 9. + 8. + 10. + 8. } else { 8. + 9. + 7. + text::wide(Style::Quiet, &said) + if self.locked { 0. } else { 7. + 10. } + 8. };
            r = Rect { x, width: px(wide), ..chip };
            let lit = crate::app::look::lit(r, hover == Some(&Press::Access)) && !self.locked;
            // Words on the card's own ground, as the line under the field
            // has them; the control's face under the pointer.
            if lit {
                p.fill(r, crate::app::theme::scale::CONTROL, t.over());
            }
            // A dot in the colour of how much it may do unasked.
            let ink = match self.current {
                Some("full") => c.status[4],
                Some("auto" | "edits") => c.status[2],
                _ => c.status[3],
            };
            let dot = Rect { x: r.x + px(8.), y: r.y + (r.height - px(9.)) / 2, width: px(9.), height: px(9.) };
            p.fill(dot, 4.5, tint(ink, 0xff));
            let mut at = dot.x + dot.width;
            if !narrow {
                at += px(7.);
                let w = px(text::wide(Style::Quiet, &said));
                p.text(Rect { x: at, width: w + 1, ..r }, &said, Style::Quiet, Align::Start, if self.locked { c.secondary } else { c.label });
                at += w;
            }
            if !self.locked {
                p.sized(Rect { x: at + px(7.), width: px(10.), ..r }, Icon::Down, 10., c.tertiary);
            }
        }
        r
    }

    /// The choices of its menu: Moonship's word and, on a line under it,
    /// what it means here, or why it cannot be taken now; whether it holds,
    /// and the key it is picked by, `NOT` where it cannot be.
    pub fn menu(&self) -> Vec<(String, bool, String)> {
        let row = |(id, kind, name, about): &(String, &'static str, &'static str, String)| {
            let why = self.not.iter().find(|(of, _)| of == id).map(|(_, why)| why);
            let under = why.unwrap_or(about);
            let title = if under.is_empty() { (*name).to_owned() } else { format!("{name}\n{under}") };
            (title, self.current == Some(*kind), if why.is_some() { NOT.to_owned() } else { format!("access:{id}") })
        };
        self.choices.iter().map(row).collect()
    }

    /// Whether the choice of that id can be taken now.
    pub fn takes(&self, id: &str) -> bool {
        self.not.iter().all(|(of, _)| of != id)
    }

    /// The one in force as what the chats of its profile begin with, as a row
    /// of a menu, under a rule, ticked where they do; its key has them do so.
    pub fn begin_rows(&self) -> Vec<(String, bool, String)> {
        let Some((kind, (begins, of))) = self.current.zip(self.begins.as_ref()) else { return vec![] };
        let of = crate::app::text_field::visible(of);
        let title = format!("Make This the Default for {of}\nNew chats and Terminals of {of} begin with {}", called(kind));
        vec![(String::new(), false, "-".to_owned()), (title, begins == kind, format!("begins:{kind}"))]
    }

    /// Planning first as a row of a menu, under a rule, ticked while it
    /// holds; its key turns it on or off.
    pub fn plan_rows(&self, key: &str) -> Vec<(String, bool, String)> {
        let Some((_, on, _)) = &self.plan else { return vec![] };
        let title = if self.plan_about.is_empty() { "Plan First".to_owned() } else { format!("Plan First\n{}", self.plan_about) };
        let rule = (String::new(), false, "-".to_owned());
        if self.choices.is_empty() { vec![(title, *on, key.to_owned())] } else { vec![rule, (title, *on, key.to_owned())] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agents_modes_read_in_moonships_words_and_planning_keeps_what_it_goes_back_to() {
        let state = J::parse(r#"{"options":[{"id":"mode","value":"plan","before":"acceptEdits","choices":[{"id":"default","name":"Ask Before Edits","access":"ask","about":"Asks before edits."},{"id":"bypassPermissions","access":"full"},{"id":"acceptEdits","access":"edits"},{"id":"plan","plan":true},{"id":"dontAsk","name":"Don’t Ask"}]}]}"#).unwrap();
        let access = Access::of(&state).unwrap();
        assert_eq!(access.choices.iter().map(|c| c.2).collect::<Vec<_>>(), ["Ask Before Edits", "Accept Edits", "Full Access"]);
        assert_eq!((access.current, access.shown.as_str()), (Some("edits"), "Accept Edits"));
        assert_eq!(access.plan, Some(("plan".into(), true, "acceptEdits".into())));
        // Planning, with no word of what comes after: the first.
        let state = J::parse(&state.text().replace(r#""before":"acceptEdits","#, "")).unwrap();
        let access = Access::of(&state).unwrap();
        assert_eq!((access.current, access.shown.as_str()), (Some("ask"), "Ask Before Edits"));
        // A mode of the agent's own that is none of them says its name.
        let state = J::parse(r#"{"options":[{"id":"mode","value":"dontAsk","shown":"Don’t Ask","choices":[{"id":"default","access":"ask"},{"id":"dontAsk","name":"Don’t Ask"}]}]}"#).unwrap();
        let access = Access::of(&state).unwrap();
        assert_eq!((access.current, access.shown.as_str(), access.plan.is_none()), (None, "Don’t Ask", true));
        // A Helper answers or may edit, for the next message alone.
        let state = J::parse(r#"{"helper":true,"options":[{"id":"mode","value":"edits","choices":[{"id":"ask","name":"Ask","access":"ask"},{"id":"edits","name":"Edits allowed","access":"edits"}]}]}"#).unwrap();
        let access = Access::of(&state).unwrap();
        assert_eq!(access.menu(), [("Ask".to_owned(), false, "access:ask".to_owned()), ("Edits allowed".to_owned(), true, "access:edits".to_owned())]);
        assert_eq!((access.said().as_str(), access.plan.is_none()), ("Edits allowed", true));
        // One that cannot be taken now has why under it, and no press; an
        // option that waits, or that is chosen elsewhere, opens nothing.
        let state = J::parse(r#"{"options":[{"id":"mode","value":"default","choices":[{"id":"default","access":"ask"},{"id":"full","access":"full","about":"Never asks.","why":"Only where Claude Code was started with it."}]}]}"#).unwrap();
        let access = Access::of(&state).unwrap();
        assert_eq!(access.menu(), [("Ask Before Edits".to_owned(), true, "access:default".to_owned()), ("Full Access\nOnly where Claude Code was started with it.".to_owned(), false, NOT.to_owned())]);
        assert_eq!((access.takes("default"), access.takes("full"), access.locked), (true, false, false));
        let waits = J::parse(&state.text().replacen(r#""id":"mode","#, r#""id":"mode","why":"Once it is quiet.","#, 1)).unwrap();
        assert!(Access::of(&waits).unwrap().locked);
        // A program before 0.29 names none: its own chip shows.
        assert!(Access::of(&J::parse(r#"{"options":[{"id":"mode","value":"default","choices":[{"id":"default","name":"Ask before edits"}]}]}"#).unwrap()).is_none());
    }
}

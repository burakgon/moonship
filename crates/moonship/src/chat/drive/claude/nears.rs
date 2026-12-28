//! Near which size Claude Code compacts a conversation by itself (0.52):
//! what it has for the model, what its person chose for that model with
//! `/autocompact`, or what a variable of its says; and what may be chosen
//! instead.

use crate::chat::js::J;

/// The variable that goes before every choice.
const VARIABLE: &str = "CLAUDE_CODE_AUTO_COMPACT_WINDOW";
/// What may be chosen. `/autocompact` takes nothing below the first.
const SIZES: [f64; 5] = [100_000., 150_000., 200_000., 300_000., 500_000.];
/// So many of them at most: the largest that are less than a model holds.
const OFFERED: usize = 4;

/// Adds to `told`, which has where it compacts, the `sizes` that may be
/// chosen and the `size` that is, or the `variable` that decides instead. A
/// Claude Code that does not say whose the size is has nothing added. `holds`
/// is what the model holds as far as that is known: with a smaller size
/// chosen, `answer` has that one in its place.
pub(super) fn tell(told: &mut J, answer: &J, holds: Option<f64>) {
    let (Some(whose), Some(size)) = (answer.str("autocompactSource"), told.num("of").filter(|of| *of > 0.)) else { return };
    if whose == "env" {
        told.set("variable", VARIABLE);
        return;
    }
    let chosen = whose == "settings";
    // One too large for the model is taken all the same and said to be, so
    // what it holds may stay unknown.
    let most = if chosen { holds.filter(|holds| *holds > size).unwrap_or(f64::INFINITY) } else { holds.unwrap_or(size).max(size) };
    let less = SIZES.iter().filter(|other| **other < most).count();
    let mut sizes = SIZES[less.saturating_sub(OFFERED)..less].to_vec();
    if chosen {
        if !sizes.contains(&size) {
            sizes.push(size);
            sizes.sort_by(f64::total_cmp);
        }
        told.set("size", size);
    }
    if !sizes.is_empty() {
        told.set("sizes", J::Arr(sizes.into_iter().map(J::from).collect()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::drive::claude::context;

    /// What is told of an answer whose size is `size`, by `whose` word.
    fn told(size: f64, whose: &str, holds: Option<f64>) -> String {
        let answer = J::obj().with("totalTokens", 50_000.).with("maxTokens", size).with("rawMaxTokens", size).with("autoCompactThreshold", size - 33_000.).with("isAutoCompactEnabled", true).with("autocompactSource", whose);
        let told = context(&answer, "/p", holds);
        ["compacts", "size", "sizes", "variable"].iter().filter_map(|what| Some(format!("{what} {}", told.get(what)?.text()))).collect::<Vec<_>>().join(" · ")
    }

    #[test]
    fn the_sizes_it_may_compact_near_are_less_than_the_model_holds_with_the_one_chosen_among_them() {
        const LARGE: Option<f64> = Some(1_000_000.);
        assert_eq!(told(1_000_000., "model-default", LARGE), "compacts 967000 · sizes [150000,200000,300000,500000]");
        // Before the first answer nothing else told what the model holds.
        assert_eq!(told(200_000., "model-default", None), "compacts 167000 · sizes [100000,150000]");
        // What Claude Code has for a model can be less than it holds.
        assert_eq!(told(400_000., "clientdata", LARGE), "compacts 367000 · sizes [150000,200000,300000,500000]");
        assert_eq!(told(300_000., "settings", LARGE), "compacts 267000 · size 300000 · sizes [150000,200000,300000,500000]");
        // One of its person's own, typed in the command.
        assert_eq!(told(120_000., "settings", Some(200_000.)), "compacts 87000 · size 120000 · sizes [100000,120000,150000]");
        // Chosen before this conversation began: what the model holds is not told, and Claude Code says it of one that is too large.
        assert_eq!(told(150_000., "settings", None), "compacts 117000 · size 150000 · sizes [150000,200000,300000,500000]");
    }

    #[test]
    fn a_variable_that_decides_is_named_and_a_claude_code_that_does_not_say_whose_the_size_is_offers_no_other() {
        assert_eq!(told(150_000., "env", Some(1_000_000.)), "compacts 117000 · variable \"CLAUDE_CODE_AUTO_COMPACT_WINDOW\"");
        let answer = |more: &str| context(&J::parse(&format!(r#"{{"totalTokens":9,"maxTokens":200000,"autoCompactThreshold":167000{more}}}"#)).unwrap(), "/p", None);
        let before = answer(r#","isAutoCompactEnabled":true"#);
        assert_eq!((before.num("compacts"), before.get("sizes"), before.get("variable")), (Some(167_000.), None, None));
        // Turned off, it compacts nowhere by itself, near no size either.
        let off = answer(r#","isAutoCompactEnabled":false,"autocompactSource":"model-default""#);
        assert_eq!((off.get("compacts"), off.get("sizes")), (None, None));
    }
}

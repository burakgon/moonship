//! What was done around an answer, gathered for a look at the files it names
//! (`chat::paths`): the program's loop only points at the steps, and what is
//! not in memory is read off it.

use super::*;
use crate::chat::paths::{Answer, Around, Did, STEPS, Step};
use std::sync::Arc;

impl Talk {
    /// Answer `id` with all that tells which files its words are of: the
    /// agent's, or what a sub-agent came back with (0.51), by its step. A step
    /// that several answers have around them is taken in once, in `made`.
    pub(super) fn named_in(&self, id: &str, made: &mut HashMap<usize, Arc<Did>>) -> Option<Answer> {
        let item = self.item(id)?;
        let text = match item.str("kind") {
            Some("text") => item.str("text")?,
            Some("step") if item.str("verb") == Some("agent") => item.str("out")?,
            _ => return None,
        };
        let folder = self.spoke_in(&item).to_owned();
        let &at = self.ids.get(id)?;
        let around = self.done_around(at, self.entries[at].turn.as_deref(), made);
        Some(Answer { id: id.to_owned(), text: text.to_owned(), around, repositories: Box::new(several::reader(folder.as_ref())), pulls: self.pulls_of(item.str("turn")), folder })
    }

    /// The folder that an answer was said in: what a sub-agent says is from
    /// the one it was sent to, and so is what its step has it come back with.
    pub(super) fn spoke_in(&self, item: &J) -> &str {
        let of = if item.str("kind") == Some("step") { item.str("id") } else { item.str("in") };
        let sent = of.and_then(|step| self.ran.here(step)).filter(|here| here.starts_with('/'));
        sent.or_else(|| self.stood_as(item.str("id")?)).unwrap_or(self.folder())
    }

    /// What was done around place `at` of the conversation, of `turn` and
    /// before it.
    pub(super) fn done_around(&self, at: usize, turn: Option<&str>, made: &mut HashMap<usize, Arc<Did>>) -> Around {
        let mut step = |n: usize| {
            let entry = &self.entries[n];
            let here = self.ran.here(&entry.id);
            match (&entry.item, entry.place) {
                (Some(item), _) => Some(Step::Known(made.entry(n).or_insert_with(|| Arc::new(Did::of(item, here))).clone())),
                (None, Some(place)) => Some(Step::Kept(place, here.map(str::to_owned))),
                (None, None) => None,
            }
        };
        let steps = |n: &usize| self.entries[*n].kind == "step";
        let of_it = |n: &usize| turn.is_some() && self.entries[*n].turn.as_deref() == turn;
        // Those after it in its turn as well: what it says it does next.
        let after = (at + 1..self.entries.len()).take_while(of_it).filter(steps).take(STEPS);
        let mut own: Vec<usize> = (0..at).rev().take_while(|n| of_it(n) || self.entries[*n].turn.is_none()).filter(|n| of_it(n) && steps(n)).take(STEPS).chain(after).collect();
        own.sort_by_key(|n| n.abs_diff(at));
        own.truncate(STEPS);
        let first = own.iter().min().copied().unwrap_or(at);
        let before = (0..first).rev().filter(|n| !of_it(n) && steps(n)).take(STEPS - own.len());
        let mut all = Around { before: before.filter_map(&mut step).collect(), own: own.iter().filter_map(|n| step(*n)).collect(), here: turn.and_then(|turn| self.ran.here(turn)).map(str::to_owned) };
        // What changed in the turn, by whatever changed it.
        all.own.extend(turn.and_then(|turn| self.ids.get(turn)).and_then(|n| step(*n)));
        all
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Taker, person, request, talk};
    use super::*;

    #[test]
    fn an_answers_files_are_looked_for_with_the_steps_of_its_turn_and_of_those_before_also_from_the_journal() {
        let mut t = talk("named-in-part");
        let lab = std::env::temp_dir().join(format!("ms-named-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&lab);
        for file in ["orbit/a/mod.rs", "orbit/b/mod.rs", "orbit/c/mod.rs", "copy/a/mod.rs"] {
            std::fs::create_dir_all(lab.join(file).parent().unwrap()).unwrap();
            std::fs::write(lab.join(file), "x").unwrap();
        }
        let lab = lab.canonicalize().unwrap();
        t.head.set("folder", lab.join("orbit").display().to_string());
        for line in [
            r#"{"id":"t1","kind":"turn","began":1000}"#,
            r#"{"id":"s1","kind":"step","verb":"edit","what":"a/mod.rs","state":"done"}"#,
            r#"{"id":"n1","kind":"text","text":"It is in mod.rs."}"#,
            r#"{"id":"s2","kind":"step","verb":"edit","what":"b/mod.rs","state":"done"}"#,
            r#"{"id":"t1","kind":"turn","began":1000,"end":"done"}"#,
            r#"{"id":"t2","kind":"turn","began":2000}"#,
            r#"{"id":"n2","kind":"text","text":"So is mod.rs."}"#,
            &format!(r#"{{"id":"g1","kind":"step","verb":"agent","what":"Look","state":"doing","here":"{}"}}"#, lab.join("copy").display()),
            r#"{"id":"n3","kind":"text","in":"g1","text":"I changed mod.rs."}"#,
            &format!(r#"{{"id":"g1","kind":"step","verb":"agent","what":"Look","state":"done","out":"mod.rs is mended.","here":"{}"}}"#, lab.join("copy").display()),
            r#"{"id":"t2","kind":"turn","began":2000,"end":"done"}"#,
            r#"{"id":"t3","kind":"turn","began":3000}"#,
        ] {
            t.put(request(line));
        }
        // The first turn's are on the disk alone by now.
        assert!(t.memory("s1").is_none() && t.memory("n1").is_none());
        assert_eq!(t.request(&person(), &request(r#"{"key":"k1","do":"paths","of":["n1","n2","n3","g1","s1","gone"]}"#), &mut Taker::default()), "");
        let until = crate::patience::patience();
        let line = loop {
            t.tick(Instant::now());
            if let Some((_, line)) = t.take_later().pop() {
                break J::parse(&line).unwrap();
            }
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(5));
        };
        let told = |id: &str| {
            let files = line.get("paths").and_then(|paths| paths.get(id)).map(J::as_arr).unwrap_or_default();
            let short = |path: &str| path.strip_prefix(&format!("{}/", lab.display())).unwrap_or(path).to_owned();
            files.iter().map(|file| file.arr("several").iter().filter_map(J::as_str).chain(file.str("path")).map(short).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>()
        };
        // Its own turn's, also what came after it; then all of the name, what
        // was touched in the turn before first; and a sub-agent's in its copy.
        assert_eq!(told("n1"), ["orbit/a/mod.rs orbit/b/mod.rs"]);
        assert_eq!(told("n2"), ["orbit/a/mod.rs orbit/b/mod.rs orbit/c/mod.rs"]);
        assert_eq!(told("n3"), ["copy/a/mod.rs"]);
        // What it came back with, too.
        assert_eq!(told("g1"), ["copy/a/mod.rs"]);
        assert_eq!(line.get("paths").map(|paths| paths.members().len()), Some(4));
        // The names of the project are let go of after a while.
        let until = t.names.wake().unwrap();
        assert!(t.wake().is_some_and(|at| at <= until));
        t.tick(until + Duration::from_secs(20));
        assert!(t.names.wake().is_none());
        std::fs::remove_dir_all(&lab).unwrap();
    }
}

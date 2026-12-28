//! What a step tells of what it brought: how much a search found by itself, and
//! where, with the whole step alone (0.52).

use super::super::drive::claude;
use super::super::drive::{Driver, side};
use super::within::{self, NO_ITEM};
use super::{ITEM_BYTES, J, Talk, bounded};
use crate::chat::found::{self, FOUND, HITS, SEEKS};
use crate::chat::given;

/// A step as clients are told it: without what is for this program alone.
pub(super) fn told(mut step: J) -> J {
    step.remove(SEEKS);
    given::told(&mut step);
    step
}

impl Talk {
    /// A step as it is put, or read of a sub-agent: one that searched says how
    /// much it found. `here` is the folder it began in, where the chat has not
    /// noted that by the step's id.
    pub(super) fn finds(&self, mut item: J, here: Option<&str>) -> J {
        if item.str("kind") != Some("step") {
            return item;
        }
        item.remove(FOUND);
        let folder = self.head.str("folder").unwrap_or_default();
        let here = here.or_else(|| self.ran.here(item.str("id")?)).map(str::to_owned);
        let Some(counts) = found::counted(&item, here.as_deref(), folder) else { return item };
        item.set(FOUND, counts);
        // The places are asked for later, when nobody knows that any more.
        if let Some(here) = here.filter(|here| here != folder) {
            let seeks = item.get(SEEKS).cloned().unwrap_or_else(J::obj);
            item.set(SEEKS, seeks.with("here", here));
        }
        item
    }

    /// The whole of a step, with the places it found and what its tool was
    /// given; and whether more of it stands in the agent's record.
    pub(super) fn gives(&self, mut item: J) -> (J, bool) {
        if item.get(FOUND).is_some()
            && let Some((hits, more)) = found::all(&item, None, self.head.str("folder").unwrap_or_default())
        {
            item.set(HITS, J::Arr(hits));
            if more > 0 {
                item.set("more", more);
            }
        }
        item.remove(SEEKS);
        let further = item.str("kind") == Some("step") && given::whole(&mut item);
        (item, further)
    }

    /// Item `id` whole. None where a part of it is read from the agent's
    /// record, off the program's loop, and it is answered by its `key` then.
    pub(super) fn whole_item(&mut self, key: &str, request: &J, driver: &dyn Driver) -> Option<Result<J, String>> {
        let Some(item) = request.str("id").and_then(|id| self.item_or_within(id)) else { return Some(Err(NO_ITEM.into())) };
        let whole = |item: J| J::obj().with("item", bounded(item, ITEM_BYTES));
        let (item, further) = self.gives(within::whole(item));
        if !further {
            return Some(Ok(whole(item)));
        }
        let claude = self.head.str("agent") == Some("claude");
        let session = driver.conversation().or_else(|| self.head.str("session").map(str::to_owned)).filter(|_| claude).unwrap_or_default();
        self.later.job("item", key, false, move || {
            let record = claude::transcript_anywhere(&session);
            let within = item.str("in").is_some();
            // What a sub-agent did stands in a record of its own.
            let beside = record.as_deref().filter(|_| within).map(side::records).unwrap_or_default();
            Ok(whole(given::from_records(item, beside.into_iter().chain(record))))
        });
        None
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Taker, person, request, talk};
    use super::*;

    #[test]
    fn a_search_says_how_much_it_found_and_where_once_it_is_asked_for() {
        let mut t = talk("gives");
        t.head = J::obj().with("agent", "claude").with("folder", "/w/orbit");
        let ran = |state: &str| request(&format!(r#"{{"id":"s1","kind":"step","verb":"run","title":"Ran","what":"rg -n main","state":"{state}","here":"/w/orbit/web","out":"a.rs:3:main()\nb.rs:9:main"}}"#));
        t.put(ran("doing"));
        assert_eq!(t.item("s1").unwrap().get(FOUND), None);
        t.take_out();
        t.put(ran("done"));
        let told = t.take_out().concat();
        assert!(told.contains(r#""found":{"files":2,"hits":2}"#) && !told.contains(SEEKS) && !told.contains("/w/orbit/web"), "{told}");
        let whole = t.request(&person(), &request(r#"{"key":"k1","do":"item","id":"s1"}"#), &mut Taker::default());
        assert!(whole.contains(r#""hits":[{"path":"web/a.rs","line":3,"text":"main()","marks":[[0,4]]},{"path":"web/b.rs","line":9"#) && !whole.contains(SEEKS), "{whole}");
        // Told anew as another, it found nothing any more.
        t.put(ran("failed"));
        assert_eq!(t.item("s1").unwrap().get(FOUND), None);
    }
}
